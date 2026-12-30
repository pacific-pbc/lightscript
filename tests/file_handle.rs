//! The file handle (docs/file-handle.md): `fs.open`, a `FileHandle`'s
//! methods and `fs.syncDir` on `--target node`, plain, under
//! `tests/golden_node.rs`'s poisoned prelude, and under node's permission
//! model, and natively on Linux and Apple Silicon macOS, each in a fresh
//! tree under this test's own temporary directory, with a set umask. Each
//! expected output is written out here, the same on every target but where
//! the document says they differ.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[cfg(target_os = "linux")]
#[path = "support/removed_dirs.rs"]
mod removed_dirs;
#[cfg(target_os = "linux")]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;

#[path = "support/socket_link.rs"]
mod socket_link;

#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use ci::node_available;
#[cfg(target_os = "linux")]
use seccomp_filter::{closes_fail, under_filter};

use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Where the native file handle builds: Linux and Apple Silicon macOS.
/// Intel macOS refuses it at compile time (`check/files.rs`).
fn native_files() -> bool {
    cfg!(target_os = "linux") || cfg!(all(target_os = "macos", target_arch = "aarch64"))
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
        .join("file_handle")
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

/// The node program: its script, in its own directory.
fn build(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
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
    script
}

/// Runs `command` (a program and its leading arguments) with `root` as its
/// last argument and working directory, under `umask`, with an empty
/// environment; fails after 30 seconds.
fn run(command: &[PathBuf], root: &Path, umask: u32) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(format!("umask {umask:03o}; exec \"$@\""))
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

/// The native program, where the native file handle runs (`native_files`).
fn build_native(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-native"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let binary = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", binary.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    binary
}

/// How a run starts: node plain, under the poisoned prelude, or under the
/// permission model with read and write granted on the run's tree and the
/// script's directory; or the native program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Plain,
    Poisoned,
    Permission,
    Native,
}

const MODES: [Mode; 4] = [Mode::Plain, Mode::Poisoned, Mode::Permission, Mode::Native];

fn command(program: &Path, mode: Mode, root: &Path) -> Vec<PathBuf> {
    match mode {
        Mode::Native => vec![program.to_path_buf()],
        Mode::Plain => vec![node(), program.to_path_buf()],
        Mode::Poisoned => vec![node(), poisoned(program)],
        Mode::Permission => {
            let dir = program.parent().unwrap().display().to_string();
            let root = root.display().to_string();
            vec![
                node(),
                "--permission".into(),
                format!("--allow-fs-read={dir}").into(),
                format!("--allow-fs-read={root}").into(),
                format!("--allow-fs-write={root}").into(),
                program.to_path_buf(),
            ]
        }
    }
}

/// Runs `source` in each of `modes`, each in a fresh tree that `fixture`
/// makes; standard output must be `expected(mode)`, and `check` then
/// inspects the tree.
fn same(
    name: &str,
    source: &str,
    modes: &[Mode],
    umask: u32,
    fixture: impl Fn(&Path),
    expected: impl Fn(Mode) -> String,
    check: impl Fn(&Path, Mode),
) {
    same_at(name, source, modes, umask, fixture, |_, mode| expected(mode), check)
}

/// `same`, where the expected output may read the run's tree, as a test
/// of what `fstat` gives compares with the file's own metadata.
fn same_at(
    name: &str,
    source: &str,
    modes: &[Mode],
    umask: u32,
    fixture: impl Fn(&Path),
    expected: impl Fn(&Path, Mode) -> String,
    check: impl Fn(&Path, Mode),
) {
    let source = format!("{HELPERS}{source}");
    let script = (node_available() && modes.iter().any(|&m| m != Mode::Native)).then(|| build(name, &source));
    let native = native_files() && modes.contains(&Mode::Native);
    let binary = native.then(|| build_native(name, &source));
    for &mode in modes {
        let (program, why) = match mode {
            Mode::Native => (&binary, "the native file handle does not build on this target"),
            _ => (&script, "node is not installed"),
        };
        let Some(program) = program else {
            eprintln!("{name}: {mode:?} skipped: {why}");
            continue;
        };
        let root = fresh(&format!("{name}-{mode:?}"));
        fixture(&root);
        let out = run(&command(program, mode, &root), &root, umask);
        assert_eq!(
            text(&out.stdout),
            expected(&root, mode),
            "{mode:?}: standard output (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(text(&out.stderr), "", "{mode:?}: standard error");
        assert_eq!(out.status.code(), Some(0), "{mode:?}: exit status (signal {:?})", out.status.signal());
        check(&root, mode);
    }
}

fn mode_bits(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

/// Whether the file system under `dir` takes a write at `offset`: ext4
/// stops at 16 TiB, while tmpfs and btrfs go on.
fn takes_write_at(dir: &Path, offset: u64) -> bool {
    use std::os::unix::fs::FileExt;
    let file = std::fs::File::create(dir.join("probe")).unwrap();
    file.write_at(b"xy", offset).is_ok()
}

const HELPERS: &str = "fn done(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn opened(r: FileHandle | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

";

#[test]
fn every_method_runs() {
    let source = "fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + \"/db\", write: true, create: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  w <= f.writeAt(0, \"hello, world\".bytes())
  print(\"writeAt: \" + done(w))
  gap <= f.writeAt(20, \"tail\".bytes())
  print(\"writeAt past the end: \" + done(gap))
  n <= f.size()
  if n is int: print(\"size: \" + n.text())
  all <= f.readAt(0, 4096)
  if all is Bytes: print(\"readAt: \" + all.hex())
  mid <= f.readAt(7, 5)
  if mid is Bytes: print(\"readAt middle: \" + mid.hex())
  past <= f.readAt(100, 10)
  if past is Bytes: print(\"readAt past the end: \" + past.length().text())
  none <= f.readAt(3, 0)
  if none is Bytes: print(\"readAt of 0: \" + none.length().text())
  huge <= f.readAt(0, 4611686018427387904)
  if huge is Bytes: print(\"readAt of 2^62: \" + huge.length().text())
  far <= f.readAt(9223372036854775807, 1)
  if far is Bytes: print(\"readAt at the largest offset: \" + far.length().text())
  negative <= f.readAt(-1, 1)
  if negative is IoError: print(\"readAt at -1: \" + negative.message)
  short <= f.readAt(0, -1)
  if short is IoError: print(\"readAt of -1: \" + short.message)
  beyond <= f.writeAt(9007199254740990, \"xy\".bytes())
  print(\"writeAt past 2^53: \" + done(beyond))
  t <= f.truncate(5)
  print(\"truncate: \" + done(t))
  n2 <= f.size()
  if n2 is int: print(\"size: \" + n2.text())
  s <= f.sync()
  print(\"sync: \" + done(s))
  full <= f.sync(full: true)
  print(\"sync full: \" + done(full))
  dir <= fs.syncDir(d)
  print(\"syncDir: \" + done(dir))
  now f.close()
  now f.close()
  after <= f.size()
  if after is IoError: print(\"size after close: \" + after.message)
  r <= fs.open(d + \"/db\")
  if r is FileHandle:
    bytes <= r.readAt(0, 100)
    if bytes is Bytes: print(\"reopened: \" + bytes.hex())
    wrong <= r.writeAt(0, \"x\".bytes())
    print(\"writeAt read-only: \" + done(wrong))
    cut <= r.truncate(0)
    print(\"truncate read-only: \" + done(cut))
    now r.close()
  kept <= fs.open(d + \"/db\", write: true)
  if kept is FileHandle:
    _ <= kept.writeAt(0, \"J\".bytes())
    rest <= kept.readAt(0, 100)
    if rest is Bytes: print(\"open for writing keeps the bytes: \" + rest.hex())
    now kept.close()
  missing <= fs.open(d + \"/missing\")
  print(\"open missing: \" + opened(missing))
  nocreate <= fs.open(d + \"/missing\", write: true)
  print(\"open missing to write: \" + opened(nocreate))
  directory <= fs.open(d + \"/sub\")
  print(\"open a directory: \" + opened(directory))
  writeDir <= fs.open(d + \"/sub\", write: true)
  print(\"open a directory to write: \" + opened(writeDir))
  syncFile <= fs.syncDir(d + \"/db\")
  print(\"syncDir of a file: \" + done(syncFile))
  syncMissing <= fs.syncDir(d + \"/missing\")
  print(\"syncDir of a missing directory: \" + done(syncMissing))
";
    // Past 2^53, node refuses a write itself, a bare "I/O failed"; native
    // leaves it to the file system, whose EFBIG it names.
    let far = if takes_write_at(&fresh("probe"), 9007199254740990) {
        "ok"
    } else {
        "I/O failed: file too large (EFBIG)"
    };
    let expected = |mode: Mode| {
        let beyond = if mode == Mode::Native { far } else { "I/O failed" };
        let sync = if mode == Mode::Permission { "sync is disabled under node --permission" } else { "ok" };
        format!(
            "writeAt: ok\nwriteAt past the end: ok\nsize: 24\n\
readAt: 68656c6c6f2c20776f726c6400000000000000007461696c\nreadAt middle: 776f726c64\n\
readAt past the end: 0\nreadAt of 0: 0\nreadAt of 2^62: 24\nreadAt at the largest offset: 0\n\
readAt at -1: a negative offset or length\nreadAt of -1: a negative offset or length\n\
writeAt past 2^53: {beyond}\ntruncate: ok\nsize: 5\nsync: {sync}\nsync full: {sync}\n\
syncDir: {sync}\nsize after close: the file handle is closed\n\
reopened: 68656c6c6f\nwriteAt read-only: the file handle is read-only\n\
truncate read-only: the file handle is read-only\n\
open for writing keeps the bytes: 4a656c6c6f\n\
open missing: not found\nopen missing to write: not found\nopen a directory: is a directory\n\
open a directory to write: is a directory\nsyncDir of a file: not a directory\n\
syncDir of a missing directory: not found\n"
        )
    };
    same(
        "methods",
        source,
        &MODES,
        0o022,
        |root| std::fs::create_dir(root.join("sub")).unwrap(),
        expected,
        |root, mode| {
            assert_eq!(std::fs::read(root.join("db")).unwrap(), b"Jello", "{mode:?}");
            assert_eq!(mode_bits(&root.join("db")), 0o644, "{mode:?}: 0644 less the umask");
        },
    );
}

/// `lock` and `unlock` check their ranges, and an exclusive lock needs a
/// handle that writes, as `F_WRLCK` does ("The handle", item 10). Native
/// only: node refuses both at compile time (`node_refuses_lock_and_unlock`).
#[test]
fn lock_and_unlock_check_their_ranges() {
    let source = "fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + \"/db\", write: true, create: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  got <= f.lock(1073741824, 1, shared: false)
  if got is bool: print(\"lock: \" + got.text())
  shared <= f.lock(1073741826, 510, shared: true)
  if shared is bool: print(\"lock shared: \" + shared.text())
  zero <= f.lock(0, 0, shared: true)
  if zero is IoError: print(\"lock of 0 bytes: \" + zero.message)
  lfar <= f.lock(9223372036854775800, 100, shared: true)
  if lfar is IoError: print(\"lock past the end: \" + lfar.message)
  edge <= f.lock(9223372036854775800, 8, shared: true)
  if edge is bool: print(\"lock to the last offset: \" + edge.text())
  ufar <= f.unlock(9223372036854775800, 100)
  print(\"unlock past the end: \" + done(ufar))
  u <= f.unlock(1073741824, 512)
  print(\"unlock: \" + done(u))
  back <= f.unlock(-1, 1)
  print(\"unlock at -1: \" + done(back))
  now f.close()
  r <= fs.open(d + \"/db\")
  if r is FileHandle:
    ex <= r.lock(0, 1, shared: false)
    if ex is IoError: print(\"exclusive lock read-only: \" + ex.message)
    sh <= r.lock(0, 1, shared: true)
    if sh is bool: print(\"shared lock read-only: \" + sh.text())
    now r.close()
";
    same(
        "locks-checked",
        source,
        &[Mode::Native],
        0o022,
        |_| {},
        |_| {
            "lock: true\nlock shared: true\nlock of 0 bytes: a lock's length must be positive\n\
lock past the end: a lock's range ends past the largest offset\nlock to the last offset: true\n\
unlock past the end: a lock's range ends past the largest offset\nunlock: ok\n\
unlock at -1: a negative offset or length\nexclusive lock read-only: the file handle is read-only\n\
shared lock read-only: true\n"
                .to_string()
        },
        |_, _| {},
    );
}

/// S1-03 (C7): node has no byte-range lock call, so `f.lock` and
/// `f.unlock`, awaited or as a `task`, are a compile error on the node
/// target, with a help line, never a lock that locks nothing
/// (docs/file-handle.md, "Node", item 2). A native `lsc check` of a program
/// that declares node as a target warns of each, and `lsc check --target
/// node` refuses each. The rest of the handle still builds for node.
#[test]
fn node_refuses_lock_and_unlock() {
    let dir = fresh("node-lock");
    for (name, call, method) in [
        ("lock", "got <= f.lock(0, 1, shared: false)", "lock"),
        ("unlock", "got <= f.unlock(0, 1)", "unlock"),
        ("lock-task", "t = task f.lock(0, 1, shared: true)\n  got <= t", "lock"),
        ("unlock-task", "t = task f.unlock(0, 1)\n  got <= t", "unlock"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        // `task` only where the call starts one: one held and never used
        // is a warning, which would come before the refusal.
        let caps = if call.starts_with("t = task ") { "fs, task" } else { "fs" };
        let source = format!(
            "// targets: native, node\nfn main[{caps}]():\n  f <= fs.open(\"db\", write: true, create: true)\n  if f is IoError: return\n  {call}\n  now f.close()\n"
        );
        std::fs::write(&src, &source).unwrap();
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
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: node build passed:\n{source}");
        assert!(!script.exists(), "{name}: node build wrote {}", script.display());
        let head = format!("method `FileHandle.{method}`: not yet on the node target");
        assert!(stderr.contains(&head), "{name}: {stderr}");
        assert!(stderr.contains("help: node has no byte-range lock call"), "{name}: {stderr}");
        let check = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(check.status.success(), "{name}: lsc check: {}", text(&check.stderr));
        assert!(text(&check.stderr).contains(&head), "{name}: lsc check warns: {}", text(&check.stderr));
        let node = lsc(&["check", "--dev", "--target", "node", src.to_str().unwrap()]);
        assert!(!node.status.success(), "{name}: lsc check --target node passed");
        let refused = text(&node.stderr);
        let first = refused.lines().next().unwrap_or("");
        assert!(first.contains(": error: ") && first.contains(&head), "{name}: {refused}");
        assert!(text(&node.stderr).contains("help: node has no byte-range lock call"), "{name}");
    }
    let other = dir.join("no-lock.lsc");
    std::fs::write(
        &other,
        "fn main[fs]():\n  f <= fs.open(\"db\", write: true, create: true)\n  if f is IoError: return\n  _ <= f.sync()\n  now f.close()\n",
    )
    .unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        other.to_str().unwrap(),
        "-o",
        dir.join("no-lock.mjs").to_str().unwrap(),
    ]);
    assert!(out.status.success(), "a handle with no lock builds for node: {}", text(&out.stderr));
}

#[test]
fn a_created_file_takes_the_umask() {
    same(
        "umask",
        "fn main[fs, args, log]():
  f <= fs.open(rootOf() + \"/db\", write: true, create: true)
  print(opened(f))
",
        &[Mode::Plain, Mode::Native],
        0o077,
        |_| {},
        |_| "ok\n".to_string(),
        |root, mode| assert_eq!(mode_bits(&root.join("db")), 0o600, "{mode:?}"),
    );
}

/// The path is checked once, at the open, under every narrowing: `fs.read`'s
/// and, with `write: true`, `fs.write`'s. `noFollow:` decides whether a link
/// at the path is followed; any other link is followed only to a path that
/// is still inside.
#[test]
fn open_checks_the_path_under_each_narrowing() {
    let source = "fn show[log](label: str, f: FileHandle | IoError):
  print(label + \": \" + opened(f))
  if f is FileHandle:
    page <= f.readAt(0, 64)
    if page is Bytes: print(label + \" reads: \" + page.hex())
    now f.close()

fn look[fs.read, log](label: str, path: str, follow: bool):
  if follow:
    f <= fs.open(path, noFollow: false)
    await show(label, f)
  else:
    f <= fs.open(path)
    await show(label, f)

fn make[fs.read, fs.write, log](label: str, path: str):
  f <= fs.open(path, write: true, create: true)
  print(label + \": \" + opened(f))
  if f is FileHandle:
    _ <= f.writeAt(0, \"made\".bytes())
    now f.close()

fn makeFollowed[fs.read, fs.write, log](label: str, path: str):
  f <= fs.open(path, write: true, create: true, noFollow: false)
  print(label + \": \" + opened(f))
  if f is FileHandle:
    _ <= f.writeAt(0, \"made\".bytes())
    now f.close()

fn syncIn[fs.write, log](label: str, path: str):
  r <= fs.syncDir(path)
  print(label + \": \" + done(r))

fn main[fs, args, log]():
  d = rootOf()
  jail = d + \"/jail\"
  <= look[fs.under(jail), log](\"inside\", jail + \"/a\", false)
  <= look[fs.under(jail), log](\"outside\", d + \"/secret\", false)
  <= look[fs.under(jail), log](\"dot-dot out\", jail + \"/../secret\", false)
  <= look[fs.under(jail), log](\"link out, noFollow\", jail + \"/out\", false)
  <= look[fs.under(jail), log](\"link out, followed\", jail + \"/out\", true)
  <= look[fs.under(jail), log](\"link in, noFollow\", jail + \"/in\", false)
  <= look[fs.under(jail), log](\"link in, followed\", jail + \"/in\", true)
  <= look[fs.under(jail), log](\"through a directory link out\", jail + \"/up/secret\", false)
  <= look[fs.under(jail), log](\"link from outside in, noFollow\", d + \"/toin\", false)
  <= look[fs.under(jail), log](\"link from outside in, followed\", d + \"/toin\", true)
  <= look[fs.under(jail), log](\"missing inside\", jail + \"/missing\", false)
  <= look[fs.under(jail), log](\"dangling inside, followed\", jail + \"/dangling\", true)
  <= make[fs.under(jail), log](\"create inside\", jail + \"/new\")
  <= makeFollowed[fs.under(jail), log](\"create inside, followed\", jail + \"/new3\")
  <= makeFollowed[fs.under(jail), log](\"create through a directory link out, followed\", jail + \"/up/new4\")
  <= make[fs.under(jail), log](\"create outside\", d + \"/new\")
  <= make[fs.under(jail), log](\"create through a directory link out\", jail + \"/up/new2\")
  <= make[fs.under(jail), log](\"create through a link at the path\", jail + \"/dangling\")
  <= make[fs.read.under(d), fs.write.under(jail), log](\"write outside fs.write's narrowing\", d + \"/secret\")
  <= make[fs.read.under(jail), fs.write.under(d), log](\"write outside fs.read's narrowing\", d + \"/secret\")
  <= make[fs.read.under(d), fs.write.under(jail), log](\"write inside both\", jail + \"/both\")
  <= syncIn[fs.under(jail), log](\"syncDir inside\", jail)
  <= syncIn[fs.under(jail), log](\"syncDir outside\", d)
  <= syncIn[fs.under(jail), log](\"syncDir of a directory link out\", jail + \"/up\")
  <= syncIn[fs.under(jail), log](\"syncDir through a directory link out\", jail + \"/up/other\")
  <= look(\"a file on the path, not narrowed\", jail + \"/a/b\", false)
  <= look[fs.under(jail), log](\"a file on the path\", jail + \"/a/b\", false)
  <= look[fs.under(jail), log](\"a file through a link on the path\", jail + \"/in/b\", false)
  <= make(\"create under a file, not narrowed\", jail + \"/a/b\")
  <= make[fs.under(jail), log](\"create under a file\", jail + \"/a/b\")
  <= syncIn(\"syncDir under a file, not narrowed\", jail + \"/a/b\")
  <= syncIn[fs.under(jail), log](\"syncDir under a file\", jail + \"/a/b\")
";
    same(
        "narrowing",
        source,
        &[Mode::Plain, Mode::Poisoned, Mode::Native],
        0o022,
        |root| {
            let jail = root.join("jail");
            std::fs::create_dir(&jail).unwrap();
            std::fs::write(jail.join("a"), "in").unwrap();
            std::fs::write(root.join("secret"), "secret").unwrap();
            std::os::unix::fs::symlink("../secret", jail.join("out")).unwrap();
            std::os::unix::fs::symlink("a", jail.join("in")).unwrap();
            std::os::unix::fs::symlink("..", jail.join("up")).unwrap();
            std::os::unix::fs::symlink("nowhere", jail.join("dangling")).unwrap();
            std::os::unix::fs::symlink("jail/a", root.join("toin")).unwrap();
            std::fs::create_dir(root.join("other")).unwrap();
        },
        |_| {
            "inside: ok\ninside reads: 696e\noutside: permission denied\ndot-dot out: permission denied\n\
link out, noFollow: is a symbolic link\nlink out, followed: permission denied\n\
link in, noFollow: is a symbolic link\nlink in, followed: ok\nlink in, followed reads: 696e\n\
through a directory link out: permission denied\n\
link from outside in, noFollow: permission denied\nlink from outside in, followed: ok\n\
link from outside in, followed reads: 696e\nmissing inside: not found\n\
dangling inside, followed: permission denied\ncreate inside: ok\n\
create inside, followed: ok\ncreate through a directory link out, followed: permission denied\n\
create outside: permission denied\ncreate through a directory link out: permission denied\n\
create through a link at the path: is a symbolic link\n\
write outside fs.write's narrowing: permission denied\nwrite outside fs.read's narrowing: permission denied\n\
write inside both: ok\nsyncDir inside: ok\nsyncDir outside: permission denied\n\
syncDir of a directory link out: not a directory\nsyncDir through a directory link out: permission denied\n\
a file on the path, not narrowed: not found\na file on the path: not found\na file through a link on the path: not found\n\
create under a file, not narrowed: not found\ncreate under a file: not found\n\
syncDir under a file, not narrowed: not a directory\nsyncDir under a file: not a directory\n"
                .to_string()
        },
        |root, mode| {
            assert_eq!(
                std::fs::read(root.join("secret")).unwrap(),
                b"secret",
                "{mode:?}: outside is unchanged"
            );
            assert!(!root.join("new4").exists(), "{mode:?}");
            assert_eq!(std::fs::read(root.join("jail/new3")).unwrap(), b"made", "{mode:?}");
            assert!(!root.join("new").exists() && !root.join("new2").exists(), "{mode:?}");
            assert!(!root.join("nowhere").exists() && !root.join("jail/nowhere").exists(), "{mode:?}");
            assert_eq!(std::fs::read(root.join("jail/new")).unwrap(), b"made", "{mode:?}");
            assert_eq!(std::fs::read(root.join("jail/both")).unwrap(), b"made", "{mode:?}");
        },
    );
}

/// A socket file `name` in folder `root`, with no process behind it. A
/// socket address (`sun_path`) holds 108 bytes on Linux and 104 on macOS,
/// which the test's temporary folders can pass, so the bind goes through a
/// short link to `root`, removed at once: in TMPDIR where the bind fits,
/// else /tmp (tests/support/socket_link.rs; a macOS CI host refuses /tmp).
fn socket_file(root: &Path, name: &str) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let link = socket_link::short_link(&format!("lsc-fh-{}-{n}", std::process::id()), name);
    std::os::unix::fs::symlink(root, &link).unwrap();
    let bound = std::os::unix::net::UnixListener::bind(link.join(name));
    std::fs::remove_file(&link).unwrap();
    drop(bound.unwrap());
}

/// A FIFO, a socket or a device is refused, and the open never waits for
/// a FIFO's other end. A socket fails at the open itself (ENXIO on Linux,
/// EOPNOTSUPP on macOS), before any fstat, which said `I/O failed` until
/// the open's error code learned it.
#[test]
fn only_a_regular_file_opens() {
    let source = "fn tryAll[fs.read, fs.write, log](label: str, path: str):
  r <= fs.open(path)
  print(label + \": \" + opened(r))
  w <= fs.open(path, write: true)
  print(label + \" to write: \" + opened(w))

fn main[fs, args, log]():
  d = rootOf()
  <= tryAll(\"fifo\", d + \"/fifo\")
  <= tryAll(\"device\", \"/dev/null\")
  <= tryAll[fs.under(d), log](\"fifo, narrowed\", d + \"/fifo\")
  <= tryAll(\"socket\", d + \"/sock\")
  <= tryAll[fs.under(d), log](\"socket, narrowed\", d + \"/sock\")
";
    same(
        "regular",
        source,
        &[Mode::Plain, Mode::Poisoned, Mode::Native],
        0o022,
        |root| {
            let status = Command::new("mkfifo").arg(root.join("fifo")).status().unwrap();
            assert!(status.success(), "mkfifo");
            // A socket file, which stays once its listener is dropped: an
            // open of it fails (ENXIO on Linux, EOPNOTSUPP on macOS) before
            // any fstat.
            socket_file(root, "sock");
        },
        |_| {
            "fifo: not a regular file\nfifo to write: not a regular file\ndevice: not a regular file\n\
device to write: not a regular file\nfifo, narrowed: not a regular file\n\
fifo, narrowed to write: not a regular file\nsocket: not a regular file\n\
socket to write: not a regular file\nsocket, narrowed: not a regular file\n\
socket, narrowed to write: not a regular file\n"
                .to_string()
        },
        |root, mode| {
            let kind = std::fs::symlink_metadata(root.join("fifo")).unwrap().file_type();
            assert!(kind.is_fifo(), "{mode:?}");
        },
    );
}

/// A socket in a held directory: a `DirHandle`'s `open` of it is `not a
/// regular file`, as `fs.open`'s is, and `fs.openDir` of it is still `not
/// a directory`. That second line pins `fs.openDir`'s answer, not the
/// split: `fs.openDir` of a socket fails with ENOTDIR, which
/// `dirOpenErrorCode` answers before `openErrorCode` could, so it passed
/// with a wider mapping too. That the directory calls keep
/// `openErrorCode` and `createErrorCode` is held
/// by reading: none of their calls gives ENXIO, ENODEV or EOPNOTSUPP here.
/// Native only: node has no `fs.openDir`.
#[test]
fn a_socket_in_a_held_directory_is_not_a_regular_file() {
    let source = "fn main[fs, args, log]():
  d = rootOf()
  h <= fs.openDir(d)
  if h is IoError:
    print(\"openDir: \" + h.message)
    return
  f <= h.open(\"sock\")
  print(\"held open: \" + opened(f))
  e <= fs.openDir(d + \"/sock\")
  if e is IoError:
    print(\"openDir of a socket: \" + e.message)
  else:
    print(\"openDir of a socket: opened\")
";
    same(
        "held-socket",
        source,
        &[Mode::Native],
        0o022,
        |root| socket_file(root, "sock"),
        |_| "held open: not a regular file\nopenDir of a socket: not a directory\n".to_string(),
        |_, _| {},
    );
}

/// A path that ends in "/" names a directory, never a regular file, so
/// `fs.open` refuses it as `not a directory` before any check: with either
/// `noFollow:`, for a create, and under a narrowing.
/// POSIX's open refuses a file or a create there too (ENOTDIR, EISDIR).
#[test]
fn a_trailing_slash_is_not_a_directory() {
    let source = "fn tryAll[fs.read, fs.write, log](label: str, path: str):
  r <= fs.open(path)
  print(label + \": \" + opened(r))
  f <= fs.open(path, noFollow: false)
  print(label + \", followed: \" + opened(f))
  w <= fs.open(path, write: true, create: true)
  print(label + \", created: \" + opened(w))

fn main[fs, args, log]():
  d = rootOf()
  <= tryAll(\"file\", d + \"/a/\")
  <= tryAll(\"directory\", d + \"/sub/\")
  <= tryAll(\"missing\", d + \"/t/\")
  <= tryAll[fs.under(d), log](\"narrowed\", d + \"/a/\")
";
    same(
        "slash",
        source,
        &MODES,
        0o022,
        |root| {
            std::fs::write(root.join("a"), "in").unwrap();
            std::fs::create_dir(root.join("sub")).unwrap();
        },
        |_| {
            ["file", "directory", "missing", "narrowed"]
                .iter()
                .map(|label| {
                    format!(
                        "{label}: not a directory\n{label}, followed: not a directory\n\
{label}, created: not a directory\n"
                    )
                })
                .collect()
        },
        |root, mode| {
            assert!(!root.join("t").exists(), "{mode:?}: nothing is created");
            assert_eq!(std::fs::read(root.join("a")).unwrap(), b"in", "{mode:?}");
        },
    );
}

/// An empty path opens nothing and syncs nothing: "the path is empty",
/// the same on node and native, and under a narrowing too,
/// since the call fails before any path is resolved (S1-01).
#[test]
fn an_empty_path_is_refused_as_empty() {
    let source = "fn tryAll[fs.read, fs.write, log](label: str):
  r <= fs.open(\"\")
  print(label + \": \" + opened(r))
  w <= fs.open(\"\", write: true, create: true)
  print(label + \", created: \" + opened(w))
  s <= fs.syncDir(\"\")
  print(label + \", syncDir: \" + done(s))

fn main[fs, args, log]():
  <= tryAll(\"empty\")
  <= tryAll[fs.under(rootOf()), log](\"empty, narrowed\")
";
    same(
        "empty",
        source,
        &MODES,
        0o022,
        |_| {},
        |_| {
            "empty: the path is empty\nempty, created: the path is empty\nempty, syncDir: the path is empty\n\
empty, narrowed: the path is empty\nempty, narrowed, created: the path is empty\n\
empty, narrowed, syncDir: the path is empty\n"
                .to_string()
        },
        |root, mode| {
            assert_eq!(std::fs::read_dir(root).unwrap().count(), 0, "{mode:?}: nothing is created");
        },
    );
}

/// `f.linked()` is true while the file has a name, `st_nlink` above 0, and
/// false once its last name is removed; the handle still reads. After the
/// close it is `the file handle is closed` ("The handle", item 8).
#[test]
fn linked_is_false_once_the_last_name_goes() {
    let source = "fn shown(r: bool | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.text()

fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + \"/db\", write: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  r <= fs.open(d + \"/db\")
  if r is IoError:
    print(\"open read-only: \" + r.message)
    return
  a <= f.linked()
  print(\"linked: \" + shown(a))
  b <= r.linked()
  print(\"linked, read-only: \" + shown(b))
  _ <= fs.remove(d + \"/db\")
  c <= f.linked()
  print(\"linked with one name left: \" + shown(c))
  _ <= fs.remove(d + \"/alias\")
  e <= f.linked()
  print(\"linked with no name: \" + shown(e))
  g <= r.linked()
  print(\"linked with no name, read-only: \" + shown(g))
  page <= f.readAt(0, 64)
  if page is Bytes: print(\"reads: \" + page.hex())
  now f.close()
  now r.close()
  h <= f.linked()
  print(\"linked after close: \" + shown(h))
";
    same(
        "linked",
        source,
        &MODES,
        0o022,
        |root| {
            std::fs::write(root.join("db"), "in").unwrap();
            std::fs::hard_link(root.join("db"), root.join("alias")).unwrap();
        },
        |_| {
            "linked: true\nlinked, read-only: true\nlinked with one name left: true\n\
linked with no name: false\nlinked with no name, read-only: false\nreads: 696e\n\
linked after close: the file handle is closed\n"
                .to_string()
        },
        |root, mode| {
            assert_eq!(std::fs::read_dir(root).unwrap().count(), 0, "{mode:?}: both names are gone");
        },
    );
}

/// The native file handle builds on Linux and Apple Silicon macOS. On
/// Intel macOS a native build that calls one is refused at compile time,
/// by name, with the target to use instead. `lsc check` and a native build
/// that names `FileHandle` in a type only are never refused.
#[test]
fn native_builds_on_linux_and_apple_silicon() {
    let dir = fresh("native");
    let built = |name: &str, source: &str| {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", dir.join(name).to_str().unwrap()]);
        if native_files() {
            assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        } else {
            assert!(!out.status.success(), "{name}");
            let refusal = "the native file handle needs Linux or Apple Silicon macOS: on Intel macOS, build a program that calls `fs.open`, `fs.syncDir` or a `FileHandle` method with `--target node`";
            assert!(text(&out.stderr).contains(refusal), "{name}: {}", text(&out.stderr));
        }
        src
    };
    let calls = built("calls", "fn main[fs]():\n  f <= fs.open(\"/tmp/x\")\n");
    let out = lsc(&["check", "--dev", calls.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    built(
        "method",
        "fn size(f: FileHandle) -> int:\n  n <= f.size()\n  if n is IoError: return 0\n  n\nfn main(): pass\n",
    );
    let typed = dir.join("typed.lsc");
    std::fs::write(&typed, "fn keep(f: FileHandle | IoError) -> bool:\n  f is IoError\nfn main(): pass\n")
        .unwrap();
    let out = lsc(&["build", "--dev", typed.to_str().unwrap(), "-o", dir.join("typed").to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// Restores each search-only directory a test made, on a panic too, so
/// that the tree can be removed.
struct Searchable(std::sync::Mutex<Vec<PathBuf>>);

impl Drop for Searchable {
    fn drop(&mut self) {
        for dir in self.0.lock().unwrap().iter() {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
        }
    }
}

/// The walk's edges, the same on node and natively on Linux and macOS
/// ("Native", item 7). A path that goes on through a FIFO is `not found`,
/// as through any file, and the open never waits on the
/// FIFO: native macOS reads the name's own type with fstatat, as Linux
/// opens it with O_PATH. A directory that may be searched and not read is
/// walked under a narrowing, with O_PATH on Linux and O_SEARCH on macOS, as
/// open(2) walks it. `fs.syncDir` of a link to a directory is
/// `not a directory`, with a narrowing or without, and `..` or a trailing
/// slash names a directory under a narrowing.
#[test]
fn a_fifo_or_a_search_only_directory_on_the_path() {
    let source = "fn tryOpen[fs.read, fs.write, log](label: str, path: str):
  r <= fs.open(path)
  print(label + \": \" + opened(r))
  if r is FileHandle:
    page <= r.readAt(0, 64)
    if page is Bytes: print(label + \" reads: \" + page.hex())
    now r.close()
  w <= fs.open(path, write: true, create: true)
  print(label + \", created: \" + opened(w))

fn syncIn[fs.write, log](label: str, path: str):
  r <= fs.syncDir(path)
  print(label + \": \" + done(r))

fn main[fs, args, log]():
  d = rootOf()
  <= tryOpen(\"through a fifo\", d + \"/fifo/x\")
  <= tryOpen[fs.under(d), log](\"through a fifo, narrowed\", d + \"/fifo/x\")
  <= tryOpen(\"search-only\", d + \"/x/f\")
  <= tryOpen[fs.under(d), log](\"search-only, narrowed\", d + \"/x/f\")
  <= syncIn(\"syncDir of a link to a directory\", d + \"/dirlink\")
  <= syncIn[fs.under(d), log](\"syncDir of a link to a directory, narrowed\", d + \"/dirlink\")
  <= syncIn[fs.under(d), log](\"syncDir of dot-dot, narrowed\", d + \"/sub/..\")
  <= syncIn[fs.under(d), log](\"syncDir with a trailing slash, narrowed\", d + \"/sub/\")
";
    let searchable = Searchable(std::sync::Mutex::new(Vec::new()));
    same(
        "edges",
        source,
        &[Mode::Plain, Mode::Poisoned, Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("sub")).unwrap();
            std::os::unix::fs::symlink("sub", root.join("dirlink")).unwrap();
            let status = Command::new("mkfifo").arg(root.join("fifo")).status().unwrap();
            assert!(status.success(), "mkfifo");
            std::fs::create_dir(root.join("x")).unwrap();
            std::fs::write(root.join("x/f"), "in").unwrap();
            searchable.0.lock().unwrap().push(root.join("x"));
            std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o311)).unwrap();
        },
        |_| {
            "through a fifo: not found\nthrough a fifo, created: not found\n\
through a fifo, narrowed: not found\nthrough a fifo, narrowed, created: not found\n\
search-only: ok\nsearch-only reads: 696e\nsearch-only, created: ok\n\
search-only, narrowed: ok\nsearch-only, narrowed reads: 696e\nsearch-only, narrowed, created: ok\n\
syncDir of a link to a directory: not a directory\n\
syncDir of a link to a directory, narrowed: not a directory\n\
syncDir of dot-dot, narrowed: ok\nsyncDir with a trailing slash, narrowed: ok\n"
                .to_string()
        },
        |root, mode| {
            let kind = std::fs::symlink_metadata(root.join("fifo")).unwrap().file_type();
            assert!(kind.is_fifo(), "{mode:?}");
            assert!(!root.join("fifo/x").exists(), "{mode:?}");
        },
    );
}

/// The pager reads pages through its own
/// interface, from a generator, and neither lists a capability: a method
/// that waits on a `FileHandle` inside is called plainly.
#[test]
fn a_handle_waits_inside_an_interface_and_a_generator() {
    let source = "interface DbFile:
  fn read(self, offset: int, n: int) -> Bytes | IoError
  fn write(self, offset: int, data: Bytes) -> null | IoError

struct Disk impl DbFile:
  f: FileHandle
  fn read(self, offset: int, n: int) -> Bytes | IoError:
    b <= self.f.readAt(offset, n)
    b
  fn write(self, offset: int, data: Bytes) -> null | IoError:
    r <= self.f.writeAt(offset, data)
    r

fn pages(d: DbFile, count: int) -> Seq<int>:
  let i = 0
  while i < count:
    p = d.read(i.mul(4, saturate), 4)
    if p is Bytes: yield p.length()
    now i = i.add(1, saturate)

fn main[fs, args, log]():
  f <= fs.open(rootOf() + \"/db\", write: true, create: true)
  if f is IoError:
    print(f.message)
    return
  d = Disk(f: f) as DbFile
  print(\"write: \" + done(d.write(0, \"aaaabbbbcc\".bytes())))
  for n in pages(d, 4):
    print(n.text())
  now f.close()
";
    same(
        "interface",
        source,
        &[Mode::Plain, Mode::Poisoned, Mode::Native],
        0o022,
        |_| {},
        |_| "write: ok\n4\n4\n2\n0\n".to_string(),
        |root, mode| assert_eq!(std::fs::read(root.join("db")).unwrap(), b"aaaabbbbcc", "{mode:?}"),
    );
}

/// `task f.readAt(o, n)` and `task f.size()` run as tasks of their own.
/// Join both before closing: yielding does not prove either operation has
/// acquired the handle. An operation started after close is refused.
#[test]
fn a_method_runs_as_a_task() {
    let source = "fn shownRead(b: Bytes | IoError) -> str:
  if b is IoError: return b.message
  b.hex()

fn shownSize(n: int | IoError) -> str:
  if n is IoError: return n.message
  n.text()

fn main[fs, args, log, task]():
  f <= fs.open(rootOf() + \"/db\", write: true, create: true)
  if f is IoError:
    print(f.message)
    return
  _ <= f.writeAt(0, \"abc\".bytes())
  t = task f.readAt(0, 3)
  s = task f.size()
  b <= t
  n <= s
  now f.close()
  late = task f.size()
  m <= late
  print(\"read: \" + shownRead(b))
  print(\"size: \" + shownSize(n))
  print(\"after close: \" + shownSize(m))
";
    same(
        "task",
        source,
        &[Mode::Plain, Mode::Poisoned, Mode::Native],
        0o022,
        |_| {},
        |_| "read: 616263\nsize: 3\nafter close: the file handle is closed\n".to_string(),
        |_, _| {},
    );
}

/// Under a narrowing, a directory on the path swapped for a link between
/// the check and the open never leads out ("Opening", item 3.3). A thread swaps `jail/d` between a directory
/// and a link to `../outside`, while the program opens `jail/d/f` again and
/// again. Each open reads the file inside, or is `permission denied` or
/// `not found`; none reads the one outside. Node walks with lstat and
/// chdir, native with openat ("Native", item 7).
#[test]
fn a_swapped_directory_never_leads_out() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let source = "fn tryOnce[fs.read, log](path: str):
  f <= fs.open(path)
  if f is IoError:
    print(f.message)
    return
  b <= f.readAt(0, 3)
  if b is Bytes: print(b.hex())
  now f.close()

fn main[fs, args, log]():
  d = rootOf()
  jail = d + \"/jail\"
  let i = 0
  while i < 2000:
    <= tryOnce[fs.under(jail), log](jail + \"/d/f\")
    now i = i.add(1, saturate)
";
    let source = format!("{HELPERS}{source}");
    let mut programs = Vec::new();
    if node_available() {
        programs.push((Mode::Plain, build("swap", &source)));
    }
    if native_files() {
        programs.push((Mode::Native, build_native("swap", &source)));
    }
    for (mode, program) in programs {
        let root = fresh(&format!("swap-{mode:?}"));
        let jail = root.join("jail");
        std::fs::create_dir_all(jail.join("d")).unwrap();
        std::fs::write(jail.join("d/f"), "in").unwrap();
        std::fs::create_dir(root.join("outside")).unwrap();
        std::fs::write(root.join("outside/f"), "out").unwrap();
        std::os::unix::fs::symlink("../outside", jail.join("link")).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let swapper = {
            let (stop, jail) = (stop.clone(), jail.clone());
            std::thread::spawn(move || {
                let mut swaps = 0u64;
                while !stop.load(Ordering::SeqCst) {
                    std::fs::rename(jail.join("d"), jail.join("parked")).unwrap();
                    std::fs::rename(jail.join("link"), jail.join("d")).unwrap();
                    std::fs::rename(jail.join("d"), jail.join("link")).unwrap();
                    std::fs::rename(jail.join("parked"), jail.join("d")).unwrap();
                    // The directory stays a while, so that some opens get through.
                    std::thread::sleep(Duration::from_micros(200));
                    swaps += 1;
                }
                swaps
            })
        };
        let out = run(&command(&program, mode, &root), &root, 0o022);
        stop.store(true, Ordering::SeqCst);
        let swaps = swapper.join().unwrap();
        assert_eq!(out.status.code(), Some(0), "{mode:?}: {}", text(&out.stderr));
        let stdout = text(&out.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 2000, "{mode:?}: one line per open");
        let inside = lines.iter().filter(|l| **l == "696e").count();
        // Between two renames `jail/d` is missing for a moment, so an open
        // that passed the check can find it gone: `not found`.
        for line in &lines {
            let allowed = ["696e", "permission denied", "not found"];
            assert!(allowed.contains(line), "{mode:?}: {line} ({swaps} swaps)");
        }
        eprintln!("{mode:?}: {inside} of 2000 opens read the file inside, over {swaps} swaps");
        assert_eq!(std::fs::read(root.join("outside/f")).unwrap(), b"out", "{mode:?}");
    }
}

/// A write handle's path is checked under `fs.read`'s narrowing and under
/// `fs.write`'s, and the two checks must name one file (a review finding). The narrowings here are disjoint,
/// `r` and `w`, so no open may succeed. A thread swaps the link `l` between `r/d`
/// and `w/d`, so that the read check can resolve `l/f` into `r` and the
/// write check into `w`. Each open is `permission denied`; neither file
/// changes.
#[test]
fn a_swap_between_the_two_checks_never_opens() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let source = "fn tryOnce[fs.read, fs.write, log](path: str):
  f <= fs.open(path, write: true)
  if f is IoError:
    print(f.message)
    return
  _ <= f.writeAt(0, \"x\".bytes())
  print(\"ok\")
  now f.close()

fn main[fs, args, log]():
  d = rootOf()
  let i = 0
  while i < 2000:
    <= tryOnce[fs.read.under(d + \"/r\"), fs.write.under(d + \"/w\"), log](d + \"/l/f\")
    now i = i.add(1, saturate)
";
    let source = format!("{HELPERS}{source}");
    let mut programs = Vec::new();
    if node_available() {
        programs.push((Mode::Plain, build("two-checks", &source)));
    }
    if native_files() {
        programs.push((Mode::Native, build_native("two-checks", &source)));
    }
    for (mode, program) in programs {
        let root = fresh(&format!("two-checks-{mode:?}"));
        for side in ["r", "w"] {
            std::fs::create_dir_all(root.join(side).join("d")).unwrap();
            std::fs::write(root.join(side).join("d/f"), side).unwrap();
        }
        std::os::unix::fs::symlink("r/d", root.join("l")).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let swapper = {
            let (stop, root) = (stop.clone(), root.clone());
            std::thread::spawn(move || {
                let mut swaps = 0u64;
                while !stop.load(Ordering::SeqCst) {
                    for to in ["w/d", "r/d"] {
                        std::os::unix::fs::symlink(to, root.join("next")).unwrap();
                        std::fs::rename(root.join("next"), root.join("l")).unwrap();
                    }
                    swaps += 1;
                }
                swaps
            })
        };
        let out = run(&command(&program, mode, &root), &root, 0o022);
        stop.store(true, Ordering::SeqCst);
        let swaps = swapper.join().unwrap();
        assert_eq!(out.status.code(), Some(0), "{mode:?}: {}", text(&out.stderr));
        let stdout = text(&out.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 2000, "{mode:?}: one line per open");
        for line in &lines {
            assert_eq!(*line, "permission denied", "{mode:?}: {swaps} swaps");
        }
        eprintln!("{mode:?}: 2000 opens refused, over {swaps} swaps");
        for side in ["r", "w"] {
            let kept = std::fs::read(root.join(side).join("d/f")).unwrap();
            assert_eq!(kept, side.as_bytes(), "{mode:?}");
        }
    }
}

/// A close keeps the locks the process holds through another handle on the
/// file, and an unlock through any handle drops them ("Native", item 5;
/// "The handle", item 10). The holder takes locks through one handle,
/// merges and splits ranges, and closes another handle on the same file;
/// a second process then finds the locked bytes held, as it finds SQLite's
/// after `unixClose` holds a close back. The holder then unlocks ranges
/// through a third handle, and the second process takes those. Native
/// only: node has no lock call ("Node", item 2).
#[test]
fn a_close_keeps_the_process_locks() {
    if !native_files() {
        eprintln!("locks: skipped: the native file handle does not build on this target");
        return;
    }
    let holder = "fn waitFor[fs.read, clock](path: str):
  let waited = 0
  while waited < 20000:
    got <= fs.info(path)
    if got is FileInfo: return
    <= clock.sleepMs(10)
    now waited = waited.add(10, saturate)

fn shown(r: bool | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.text()

fn main[fs, args, log, clock]():
  d = rootOf()
  a <= fs.open(d + \"/db\", write: true, create: true)
  if a is IoError:
    print(\"open a: \" + a.message)
    return
  b <= fs.open(d + \"/db\", write: true)
  if b is IoError:
    print(\"open b: \" + b.message)
    return
  l1 <= a.lock(100, 1, shared: false)
  l2 <= a.lock(101, 1, shared: false)
  u1 <= a.unlock(101, 1)
  l3 <= a.lock(100, 1, shared: true)
  l4 <= a.lock(200, 10, shared: false)
  u2 <= a.unlock(204, 2)
  print(\"a: \" + shown(l1) + \" \" + shown(l2) + \" \" + done(u1) + \" \" + shown(l3) + \" \" + shown(l4) + \" \" + done(u2))
  now b.close()
  _ <= fs.writeText(d + \"/held\", \"1\")
  <= waitFor(d + \"/go\")
  c <= fs.open(d + \"/db\", write: true)
  if c is IoError:
    print(\"open c: \" + c.message)
    return
  l5 <= c.lock(100, 1, shared: false)
  u3 <= c.unlock(100, 1)
  print(\"c: \" + shown(l5) + \" \" + done(u3))
  _ <= fs.writeText(d + \"/dropped\", \"1\")
  <= waitFor(d + \"/go2\")
  u4 <= c.unlock(200, 10)
  print(\"c: \" + done(u4))
  now c.close()
  _ <= fs.writeText(d + \"/cleared\", \"1\")
  <= waitFor(d + \"/go3\")
  now a.close()
  print(\"done\")
";
    let prober = "fn probe[fs, log](f: FileHandle, at: int) -> str:
  got <= f.lock(at, 1, shared: false)
  if got is IoError: return got.message
  if got:
    _ <= f.unlock(at, 1)
  got.text()

fn main[fs, args, log]():
  f <= fs.open(rootOf() + \"/db\", write: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  p100 <= probe(f, 100)
  p203 <= probe(f, 203)
  p205 <= probe(f, 205)
  print(p100 + \" \" + p203 + \" \" + p205)
  now f.close()
";
    let holder = build_native("lock-holder", &format!("{HELPERS}{holder}"));
    let prober = build_native("lock-prober", &format!("{HELPERS}{prober}"));
    let root = fresh("locks-Native");
    let wait = |name: &str| {
        let mut waited = 0;
        while !root.join(name).exists() {
            assert!(waited < 10_000, "no {name} after 10 seconds");
            std::thread::sleep(Duration::from_millis(10));
            waited += 10;
        }
    };
    let child = Command::new(&holder)
        .arg(&root)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let probe = || {
        let out = run(std::slice::from_ref(&prober), &root, 0o022);
        assert_eq!(text(&out.stderr), "", "prober: standard error");
        text(&out.stdout)
    };
    wait("held");
    // Bytes 100, 200-203 and 206-209 are held; 101 and 204-205 were let go.
    assert_eq!(probe(), "false false true\n", "after the other handle's close");
    std::fs::write(root.join("go"), "1").unwrap();
    wait("dropped");
    assert_eq!(probe(), "true false true\n", "after the unlock of 100 through a third handle");
    std::fs::write(root.join("go2"), "1").unwrap();
    wait("cleared");
    assert_eq!(probe(), "true true true\n", "after the last unlock and close");
    std::fs::write(root.join("go3"), "1").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(text(&out.stderr), "", "holder: standard error");
    assert_eq!(text(&out.stdout), "a: true true ok true true ok\nc: true ok\nc: ok\ndone\n", "holder");
}

/// The runtime's own closes of a file keep the locks the process holds on
/// it through a `FileHandle` ("Native", item 5.4.4): each goes through the
/// lock table, which holds it back while a lock is held. The holder locks
/// byte 100 through a handle, then reads, writes, appends to, watches and
/// redirects a child's standard input from the same file, each of which
/// opens and closes it; a second process still finds the byte held. After
/// the holder's unlock the byte is free. On macOS the table is
/// runtime/capabilities.lsc's, which the C io, `fs.readTextStrict`,
/// `fs.writeText`, `fs.watch`'s descriptor and `fs.tryLock` close through;
/// on Linux it is runtime/io.lsc's. Native only: node has no lock call
/// ("Node", item 2).
#[test]
fn the_runtime_closes_keep_the_process_locks() {
    if !native_files() {
        eprintln!("io closes: skipped: the native file handle does not build on this target");
        return;
    }
    let holder = "fn waitFor[fs.read, clock](path: str):
  let waited = 0
  while waited < 20000:
    got <= fs.info(path)
    if got is FileInfo: return
    <= clock.sleepMs(10)
    now waited = waited.add(10, saturate)

fn shown(r: bool | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.text()

fn main[fs, args, log, clock, proc]():
  d = rootOf()
  db = d + \"/db\"
  a <= fs.open(db, write: true, create: true)
  if a is IoError:
    print(\"open: \" + a.message)
    return
  l <= a.lock(100, 1, shared: false)
  print(\"lock: \" + shown(l))
  t <= fs.readTextStrict(db)
  if t is IoError: print(\"readText: \" + t.message)
  b <= fs.readBytes(db)
  if b is IoError: print(\"readBytes: \" + b.message)
  w1 <= fs.writeText(db, \"x\")
  print(\"writeText: \" + done(w1))
  w2 <= fs.writeText(db, \"y\", mode: 0o644)
  print(\"writeText, mode: \" + done(w2))
  w3 <= fs.writeBytes(db, \"z\".bytes())
  print(\"writeBytes: \" + done(w3))
  w4 <= fs.appendText(db, \"w\")
  print(\"appendText: \" + done(w4))
  w5 <= fs.appendBytes(db, \"v\".bytes())
  print(\"appendBytes: \" + done(w5))
  m <= fs.chmod(db, mode: 0o644)
  print(\"chmod: \" + done(m))
  w <= fs.watch(db)
  if w is Watch:
    now w.close()
  else:
    print(\"watch: \" + w.message)
  p <= proc.start(\"/bin/cat\", args: [], stdin: db, stdout: \"/dev/null\")
  if p is IoError:
    print(\"proc.start: \" + p.message)
  else:
    _ <= p.wait()
  _ <= fs.writeText(d + \"/held\", \"1\")
  <= waitFor(d + \"/go\")
  u <= a.unlock(100, 1)
  print(\"unlock: \" + done(u))
  now a.close()
  _ <= fs.writeText(d + \"/cleared\", \"1\")
  print(\"done\")
";
    let prober = "fn main[fs, args, log]():
  f <= fs.open(rootOf() + \"/db\", write: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  got <= f.lock(100, 1, shared: false)
  if got is IoError:
    print(got.message)
  else:
    print(got.text())
  now f.close()
";
    let holder = build_native("close-holder", &format!("{HELPERS}{holder}"));
    let prober = build_native("close-prober", &format!("{HELPERS}{prober}"));
    let root = fresh("closes-Native");
    let wait = |name: &str| {
        let mut waited = 0;
        while !root.join(name).exists() {
            assert!(waited < 10_000, "no {name} after 10 seconds");
            std::thread::sleep(Duration::from_millis(10));
            waited += 10;
        }
    };
    let child = Command::new(&holder)
        .arg(&root)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let probe = || {
        let out = run(std::slice::from_ref(&prober), &root, 0o022);
        assert_eq!(text(&out.stderr), "", "prober: standard error");
        text(&out.stdout)
    };
    wait("held");
    assert_eq!(probe(), "false\n", "after each of the runtime's closes of the file");
    std::fs::write(root.join("go"), "1").unwrap();
    wait("cleared");
    assert_eq!(probe(), "true\n", "after the holder's unlock");
    let out = child.wait_with_output().unwrap();
    assert_eq!(text(&out.stderr), "", "holder: standard error");
    assert_eq!(
        text(&out.stdout),
        "lock: true\nwriteText: ok\nwriteText, mode: ok\nwriteBytes: ok\nappendText: ok\nappendBytes: ok\n\
chmod: ok\nunlock: ok\ndone\n",
        "holder"
    );
    assert_eq!(std::fs::read(root.join("db")).unwrap(), b"zwv");
}

// The handle's flock(2) locks and a DirHandle's `rename`, `remove` and
// `list` (docs/file-handle.md, "Whole-file locks" and "Names in a held
// directory").

/// What another process finds of `path`'s flock(2) lock: "held" when a
/// lock of that kind (exclusive, or with `shared` shared) would wait, else
/// "free". It takes the lock through an open file description of its own,
/// with std's `File::try_lock`, which is flock(LOCK_EX | LOCK_NB) on Linux
/// and macOS, as `flock -n` is, and lets it go at once.
fn flock_probe(path: &Path, shared: bool) -> &'static str {
    let file = std::fs::File::open(path).unwrap();
    let got = if shared { file.try_lock_shared() } else { file.try_lock() };
    match got {
        Ok(()) => {
            file.unlock().unwrap();
            "free"
        }
        Err(std::fs::TryLockError::WouldBlock) => "held",
        Err(e) => panic!("flock probe of {}: {e}", path.display()),
    }
}

/// Waits up to 10 seconds for the file `name` under `root`, a step's
/// marker that a program writes.
fn wait_for(root: &Path, name: &str) {
    let mut waited = 0;
    while !root.join(name).exists() {
        assert!(waited < 10_000, "no {name} after 10 seconds");
        std::thread::sleep(Duration::from_millis(10));
        waited += 10;
    }
}

/// A LightScript `waitFor(path)`: up to 20 seconds for the test's marker.
const WAIT_FOR: &str = "fn waitFor[fs.read, clock](path: str):
  let waited = 0
  while waited < 20000:
    got <= fs.info(path)
    if got is FileInfo: return
    <= clock.sleepMs(10)
    now waited = waited.add(10, saturate)

fn shown(r: bool | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.text()

";

/// `f.flock(shared: b)` is flock(2) with LOCK_NB: false while another open
/// file description holds a lock that conflicts, here the test's own
/// exclusive one, as a bash `flock -w 60` holds it; true once it is free.
/// The lock belongs to the handle's open file description, so a second
/// handle in the same process is another holder; `f.unflock()` and a close
/// let it go. An exclusive flock needs a handle that writes, as an
/// exclusive `lock` does; a shared one does not. Native only.
#[test]
fn flock_excludes_another_holder() {
    if !native_files() {
        eprintln!("flock: skipped: the native file handle does not build on this target");
        return;
    }
    let holder = "fn main[fs, args, log, clock]():
  d = rootOf()
  path = d + \"/lock\"
  f <= fs.open(path, write: true, create: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  busy <= f.flock(shared: false)
  busy_shared <= f.flock(shared: true)
  print(\"while another holds it: \" + shown(busy) + \" \" + shown(busy_shared))
  _ <= fs.writeText(d + \"/tried\", \"1\")
  <= waitFor(d + \"/go\")
  ex <= f.flock(shared: false)
  again <= f.flock(shared: false)
  print(\"exclusive: \" + shown(ex) + \" \" + shown(again))
  _ <= fs.writeText(d + \"/exclusive\", \"1\")
  <= waitFor(d + \"/go2\")
  sh <= f.flock(shared: true)
  print(\"shared: \" + shown(sh))
  _ <= fs.writeText(d + \"/shared\", \"1\")
  <= waitFor(d + \"/go3\")
  un <= f.unflock()
  print(\"unflock: \" + done(un))
  _ <= fs.writeText(d + \"/released\", \"1\")
  <= waitFor(d + \"/go4\")
  g <= fs.open(path, write: true)
  if g is IoError:
    print(\"open g: \" + g.message)
    return
  g_ex <= g.flock(shared: false)
  f_ex <= f.flock(shared: false)
  now g.close()
  f_ex2 <= f.flock(shared: false)
  print(\"two handles: \" + shown(g_ex) + \" \" + shown(f_ex) + \" \" + shown(f_ex2))
  now f.close()
  _ <= fs.writeText(d + \"/closed\", \"1\")
  <= waitFor(d + \"/go5\")
  after <= f.flock(shared: false)
  after_un <= f.unflock()
  print(\"after close: \" + shown(after) + \", \" + done(after_un))
  r <= fs.open(path)
  if r is FileHandle:
    r_ex <= r.flock(shared: false)
    r_sh <= r.flock(shared: true)
    r_un <= r.unflock()
    print(\"read-only: \" + shown(r_ex) + \", \" + shown(r_sh) + \", \" + done(r_un))
    now r.close()
  print(\"done\")
";
    let holder = build_native("flock-holder", &format!("{HELPERS}{WAIT_FOR}{holder}"));
    let root = fresh("flock-Native");
    let lock = root.join("lock");
    std::fs::write(&lock, "").unwrap();
    let other = std::fs::File::open(&lock).unwrap();
    other.try_lock().unwrap();
    let child = Command::new(&holder)
        .arg(&root)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for(&root, "tried");
    other.unlock().unwrap();
    drop(other);
    std::fs::write(root.join("go"), "1").unwrap();
    wait_for(&root, "exclusive");
    assert_eq!(flock_probe(&lock, false), "held", "exclusive, against an exclusive probe");
    assert_eq!(flock_probe(&lock, true), "held", "exclusive, against a shared probe");
    std::fs::write(root.join("go2"), "1").unwrap();
    wait_for(&root, "shared");
    assert_eq!(flock_probe(&lock, false), "held", "shared, against an exclusive probe");
    assert_eq!(flock_probe(&lock, true), "free", "shared, against a shared probe");
    std::fs::write(root.join("go3"), "1").unwrap();
    wait_for(&root, "released");
    assert_eq!(flock_probe(&lock, false), "free", "after unflock");
    std::fs::write(root.join("go4"), "1").unwrap();
    wait_for(&root, "closed");
    assert_eq!(flock_probe(&lock, false), "free", "after the close");
    std::fs::write(root.join("go5"), "1").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(text(&out.stderr), "", "holder: standard error");
    assert_eq!(
        text(&out.stdout),
        "while another holds it: false false\nexclusive: true true\nshared: true\nunflock: ok\n\
two handles: true false true\n\
after close: the file handle is closed, the file handle is closed\n\
read-only: the file handle is read-only, true, ok\ndone\n",
        "holder"
    );
}

/// A flock and an fcntl `lock` are different kinds of lock. On Linux they
/// never exclude each other, so one process holds both on one file, and a
/// close that the lock table holds back, since the process still holds an
/// fcntl lock on the file ("Native", item 5), still lets the closed
/// handle's flock go: the close unlocks it first, as `fs.tryLock`'s close
/// does (runtime/file-locks.lsc). On macOS the process's own fcntl lock
/// shuts out its flock ("Whole-file locks", item 5).
#[test]
fn a_held_back_close_lets_the_flock_go() {
    if !native_files() {
        eprintln!("flock close: skipped: the native file handle does not build on this target");
        return;
    }
    let holder = "fn main[fs, args, log, clock]():
  d = rootOf()
  path = d + \"/lock\"
  a <= fs.open(path, write: true, create: true)
  if a is IoError:
    print(\"open a: \" + a.message)
    return
  b <= fs.open(path, write: true)
  if b is IoError:
    print(\"open b: \" + b.message)
    return
  l <= a.lock(0, 1, shared: false)
  fl <= b.flock(shared: false)
  print(\"lock, then flock: \" + shown(l) + \" \" + shown(fl))
  _ <= fs.writeText(d + \"/both\", \"1\")
  <= waitFor(d + \"/go\")
  now b.close()
  _ <= fs.writeText(d + \"/closed\", \"1\")
  <= waitFor(d + \"/go2\")
  u <= a.unlock(0, 1)
  print(\"unlock: \" + done(u))
  now a.close()
  print(\"done\")
";
    let holder = build_native("flock-close", &format!("{HELPERS}{WAIT_FOR}{holder}"));
    let root = fresh("flock-close-Native");
    let lock = root.join("lock");
    let child = Command::new(&holder)
        .arg(&root)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for(&root, "both");
    assert_eq!(flock_probe(&lock, false), "held", "b's flock");
    std::fs::write(root.join("go"), "1").unwrap();
    wait_for(&root, "closed");
    if cfg!(target_os = "linux") {
        assert_eq!(flock_probe(&lock, false), "free", "after b's close, a's fcntl lock still held");
    }
    std::fs::write(root.join("go2"), "1").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(text(&out.stderr), "", "holder: standard error");
    // macOS keeps both kinds on one list per file, each flock owned by its
    // open file description and each fcntl lock by the process, so there
    // the process's own fcntl lock shuts out its flock.
    let both = if cfg!(target_os = "linux") { "true true" } else { "true false" };
    assert_eq!(text(&out.stdout), format!("lock, then flock: {both}\nunlock: ok\ndone\n"), "holder");
    assert_eq!(flock_probe(&lock, false), "free", "after the holder ends");
}

/// Node has no flock call, so `f.flock` and `f.unflock`, awaited or as a
/// `task`, are a compile error on the node target, as `f.lock` and
/// `f.unlock` are (docs/file-handle.md, "Node", item 2): a lock that
/// locked nothing would let a second writer in beside a bash `flock`.
#[test]
fn node_refuses_flock_and_unflock() {
    let dir = fresh("node-flock");
    for (name, call, method) in [
        ("flock", "got <= f.flock(shared: false)", "flock"),
        ("unflock", "got <= f.unflock()", "unflock"),
        ("flock-task", "t = task f.flock(shared: true)\n  got <= t", "flock"),
        ("unflock-task", "t = task f.unflock()\n  got <= t", "unflock"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let caps = if call.starts_with("t = task ") { "fs, task" } else { "fs" };
        let source = format!(
            "// targets: native, node\nfn main[{caps}]():\n  f <= fs.open(\"lock\", write: true, create: true)\n  if f is IoError: return\n  {call}\n  now f.close()\n"
        );
        std::fs::write(&src, &source).unwrap();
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
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: node build passed:\n{source}");
        assert!(!script.exists(), "{name}: node build wrote {}", script.display());
        let head = format!("method `FileHandle.{method}`: not yet on the node target");
        assert!(stderr.contains(&head), "{name}: {stderr}");
        assert!(stderr.contains("help: node has no flock call"), "{name}: {stderr}");
        let check = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(check.status.success(), "{name}: lsc check: {}", text(&check.stderr));
        assert!(text(&check.stderr).contains(&head), "{name}: lsc check warns: {}", text(&check.stderr));
        let node = lsc(&["check", "--dev", "--target", "node", src.to_str().unwrap()]);
        assert!(!node.status.success(), "{name}: lsc check --target node passed");
        let refused = text(&node.stderr);
        let first = refused.lines().next().unwrap_or("");
        assert!(first.contains(": error: ") && first.contains(&head), "{name}: {refused}");
    }
}

/// `flock` takes one `bool`, `shared:`, and `unflock` none; both wait, so
/// each needs `<=` or `await`.
#[test]
fn flock_checks_its_arguments_and_its_wait() {
    let dir = fresh("flock-check");
    for (name, call, said) in [
        ("no-shared", "got <= f.flock()", "`flock` takes 1 "),
        ("int-shared", "got <= f.flock(shared: 1)", "bool"),
        ("unflock-arg", "got <= f.unflock(true)", "`unflock` takes 0 "),
        ("no-wait", "got = f.flock(shared: true)", "`flock` waits for I/O"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!(
            "fn main[fs]():\n  f <= fs.open(\"lock\", write: true, create: true)\n  if f is IoError: return\n  {call}\n  _ = got\n  now f.close()\n"
        );
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(text(&out.stderr).contains(said), "{name}: {}", text(&out.stderr));
    }
}

/// The helpers of the tests of a DirHandle's names: an `IoError`'s member
/// and message, or "ok"; and a listing's names, comma-separated.
const NAME_HELPERS: &str = "fn member(r: null | IoError) -> str:
  if r is UncertainError: return \"UncertainError\"
  if r is NotFoundError: return \"NotFoundError\"
  if r is PermissionError: return \"PermissionError\"
  if r is IsDirError: return \"IsDirError\"
  if r is NotDirError: return \"NotDirError\"
  if r is IsLinkError: return \"IsLinkError\"
  if r is NotEmptyError: return \"NotEmptyError\"
  if r is ExistsError: return \"ExistsError\"
  if r is CrossDeviceError: return \"CrossDeviceError\"
  if r is InvalidError: return \"InvalidError\"
  if r is ClosedError: return \"ClosedError\"
  if r is InvalidDataError: return \"InvalidDataError\"
  if r is UnsupportedError: return \"UnsupportedError\"
  if r is OtherIoError: return \"OtherIoError\"
  if r is IoError: return \"IoError\"
  \"ok\"

fn said(r: null | IoError) -> str:
  if r is IoError: return member(r) + \" \" + r.message
  \"ok\"

fn names(r: List<str> | IoError) -> str:
  if r:
    | is IoError: member(r) + \" \" + r.message
    | else: r.join(\",\")

";

/// `top` under `root`: files `a` and `b`, a directory `c` holding `inner`,
/// an empty directory `e`, and `link`, a symbolic link to `c`.
fn dir_fixture(root: &Path) {
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::fs::write(top.join("a"), "A").unwrap();
    std::fs::write(top.join("b"), "B").unwrap();
    std::fs::create_dir(top.join("c")).unwrap();
    std::fs::write(top.join("c").join("inner"), "x").unwrap();
    std::fs::create_dir(top.join("e")).unwrap();
    std::os::unix::fs::symlink("c", top.join("link")).unwrap();
}

/// A DirHandle's `rename(from, to)`, `remove(name)` and `list()`, each on
/// single names in the held directory (docs/file-handle.md, "Names in a
/// held directory"). `rename` replaces an existing file at `to` in one
/// step; a definite failure is the member of its errno. `remove` takes a
/// file or a link, never following it, and refuses a directory. `list`
/// gives the names sorted, never `.` or `..`, through an open file
/// description of its own, so a second `list` gives the same names. Each of
/// `rename` and `remove` needs a handle opened with `write: true`; `list`
/// does not. Native only.
#[test]
fn a_dir_handle_renames_removes_and_lists() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  first <= d.list()
  print(\"list: \" + names(first))
  second <= d.list()
  print(\"list again: \" + names(second))
  r1 <= d.rename(\"a\", \"a2\")
  print(\"rename: \" + said(r1))
  r2 <= d.rename(\"a2\", \"b\")
  print(\"rename over a file: \" + said(r2))
  r3 <= d.rename(\"missing\", \"x\")
  print(\"rename a missing name: \" + said(r3))
  r4 <= d.rename(\"b\", \"c\")
  print(\"rename a file over a directory: \" + said(r4))
  r5 <= d.rename(\"e\", \"b\")
  print(\"rename a directory over a file: \" + said(r5))
  r6 <= d.rename(\"e\", \"c\")
  print(\"rename a directory over one not empty: \" + said(r6))
  r7 <= d.rename(\"b\", \"x/y\")
  print(\"rename to a path: \" + said(r7))
  r8 <= d.rename(\"..\", \"z\")
  print(\"rename ..: \" + said(r8))
  m1 <= d.remove(\"link\")
  print(\"remove a link to a directory: \" + said(m1))
  m2 <= d.remove(\"c\")
  print(\"remove a directory: \" + said(m2))
  m3 <= d.remove(\"missing\")
  print(\"remove a missing name: \" + said(m3))
  m4 <= d.remove(\"b\")
  print(\"remove a file: \" + said(m4))
  m5 <= d.remove(\".\")
  print(\"remove .: \" + said(m5))
  last <= d.list()
  print(\"list: \" + names(last))
  now d.close()
  after <= d.list()
  print(\"list after close: \" + names(after))
  moved <= d.rename(\"c\", \"c2\")
  print(\"rename after close: \" + said(moved))
  ro <= fs.openDir(root + \"/top\", write: false)
  if ro is IoError:
    print(\"openDir read-only: \" + ro.message)
    return
  q1 <= ro.rename(\"c\", \"c2\")
  print(\"rename read-only: \" + said(q1))
  q2 <= ro.remove(\"e\")
  print(\"remove read-only: \" + said(q2))
  q3 <= ro.list()
  print(\"list read-only: \" + names(q3))
  now ro.close()
"
    );
    same(
        "dir-names",
        &source,
        &[Mode::Native],
        0o022,
        dir_fixture,
        |_| {
            "list: a,b,c,e,link\nlist again: a,b,c,e,link\nrename: ok\nrename over a file: ok\n\
rename a missing name: NotFoundError not found\n\
rename a file over a directory: IsDirError is a directory\n\
rename a directory over a file: NotDirError not a directory\n\
rename a directory over one not empty: NotEmptyError not empty\n\
rename to a path: InvalidError not a single name\nrename ..: InvalidError not a single name\n\
remove a link to a directory: ok\nremove a directory: IsDirError is a directory\n\
remove a missing name: NotFoundError not found\nremove a file: ok\n\
remove .: InvalidError not a single name\nlist: c,e\n\
list after close: ClosedError the directory handle is closed\n\
rename after close: ClosedError the directory handle is closed\n\
rename read-only: InvalidError the directory handle is read-only\n\
remove read-only: InvalidError the directory handle is read-only\nlist read-only: c,e\n"
                .to_string()
        },
        |root, _| {
            let top = root.join("top");
            assert_eq!(std::fs::read_to_string(top.join("c").join("inner")).unwrap(), "x", "c kept");
            assert!(top.join("e").is_dir(), "e kept");
            for gone in ["a", "a2", "b", "link"] {
                assert!(std::fs::symlink_metadata(top.join(gone)).is_err(), "{gone} is gone");
            }
        },
    );
}

/// `noReplace: true` moves to an absent name, but every existing directory
/// entry, including a dangling link, is an `ExistsError`. The bool may be
/// computed and is evaluated once. Explicit false and the omitted option
/// retain replacement, without following a link at the destination.
#[test]
fn a_dir_handle_rename_can_refuse_every_existing_entry() {
    let source = format!(
        "{NAME_HELPERS}{}",
        r#"fn chosen[log](value: bool) -> bool:
  print("choose " + value.text())
  value

fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top", write: true)
  if d is IoError:
    print("openDir: " + d.message)
    return
  moved <= d.rename("move", "absent", noReplace: chosen(true))
  print("absent: " + said(moved))
  for name in ["file", "link", "dangling", "dir"]:
    r <= d.rename("source", name, noReplace: true)
    print(name + ": " + said(r))
  replaced <= d.rename("replace", "false-target", noReplace: chosen(false))
  print("false: " + said(replaced))
  defaulted <= d.rename("default", "default-target")
  print("default: " + said(defaulted))
  _ <= now d.close()
"#
    );
    same(
        "dir-rename-no-replace",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            for name in ["move", "source", "replace", "default", "file", "referent"] {
                std::fs::write(top.join(name), name).unwrap();
                std::fs::hard_link(top.join(name), top.join(format!("saved-{name}"))).unwrap();
            }
            std::fs::write(top.join("false-target"), "old false target").unwrap();
            std::os::unix::fs::symlink("referent", top.join("default-target")).unwrap();
            std::os::unix::fs::symlink("referent", top.join("link")).unwrap();
            std::os::unix::fs::symlink("missing", top.join("dangling")).unwrap();
            std::fs::create_dir(top.join("dir")).unwrap();
            std::fs::write(top.join("dir/inner"), "inner").unwrap();
        },
        |_| {
            "choose true\nabsent: ok\nfile: ExistsError already exists\n\
link: ExistsError already exists\ndangling: ExistsError already exists\n\
dir: ExistsError already exists\nchoose false\nfalse: ok\ndefault: ok\n"
                .to_string()
        },
        |root, _| {
            use std::os::unix::fs::MetadataExt;
            let top = root.join("top");
            for (name, original) in [
                ("absent", "move"),
                ("source", "source"),
                ("file", "file"),
                ("false-target", "replace"),
                ("default-target", "default"),
                ("referent", "referent"),
            ] {
                assert_eq!(std::fs::read_to_string(top.join(name)).unwrap(), original, "{name}");
                let got = std::fs::symlink_metadata(top.join(name)).unwrap();
                let saved = std::fs::symlink_metadata(top.join(format!("saved-{original}"))).unwrap();
                assert_eq!((got.dev(), got.ino()), (saved.dev(), saved.ino()), "{name}: identity");
            }
            assert_eq!(std::fs::read_link(top.join("link")).unwrap(), Path::new("referent"));
            assert_eq!(std::fs::read_link(top.join("dangling")).unwrap(), Path::new("missing"));
            assert!(!top.join("missing").exists(), "the dangling link was not followed");
            assert_eq!(std::fs::read_to_string(top.join("dir/inner")).unwrap(), "inner");
            for name in ["move", "replace", "default"] {
                assert!(std::fs::symlink_metadata(top.join(name)).is_err(), "{name}: source is gone");
            }
        },
    );
}

/// A no-replace refusal must preserve the *directory entries*, not just
/// bytes reachable through an alias. Darwin's RENAME_EXCL alone can succeed
/// on a same-vnode rename, including case and normalization aliases.
#[cfg(target_os = "macos")]
#[test]
fn no_replace_refuses_same_inode_and_spelling_aliases_on_darwin() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;

    if !native_files() {
        return;
    }
    let source = format!(
        "{HELPERS}{NAME_HELPERS}{}",
        r#"fn main[fs, args, log]():
  for (label, from, to) in [
    ("exact", "source", "source"),
    ("hardlink", "source", "target"),
    ("case", "MixedCase", "mixedcase"),
    ("unicode", "caf\u{e9}", "cafe\u{301}")
  ]:
    d <= fs.openDir(rootOf() + "/" + label, write: true)
    if d is IoError: return
    r <= d.rename(from, to, noReplace: true)
    print(label + ": " + said(r))
    missing <= d.rename("missing", to, noReplace: true)
    print(label + " missing source: " + said(missing))
    _ <= now d.close()
"#
    );
    let binary = build_native("dir-rename-no-replace-aliases", &source);
    let root = fresh("dir-rename-no-replace-aliases");
    let cases = [
        ("exact", "source", "source"),
        ("hardlink", "source", "target"),
        ("case", "MixedCase", "mixedcase"),
        ("unicode", "caf\u{e9}", "cafe\u{301}"),
    ];
    for (label, from, to) in cases {
        let dir = root.join(label);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(from), "original").unwrap();
        if label == "hardlink" {
            std::fs::hard_link(dir.join(from), dir.join(to)).unwrap();
        } else if !dir.join(to).exists() {
            // On a sensitive filesystem these spellings may be distinct.
            // Keep the target existing there too; the required result is
            // ExistsError on either kind of filesystem.
            std::fs::write(dir.join(to), "distinct target").unwrap();
        }
    }
    let snapshot = || {
        cases
            .iter()
            .map(|(label, _, _)| {
                let mut entries: Vec<_> = std::fs::read_dir(root.join(label))
                    .unwrap()
                    .map(|entry| {
                        let entry = entry.unwrap();
                        let meta = std::fs::symlink_metadata(entry.path()).unwrap();
                        (
                            entry.file_name().as_bytes().to_vec(),
                            meta.dev(),
                            meta.ino(),
                            meta.nlink(),
                            std::fs::read(entry.path()).unwrap(),
                        )
                    })
                    .collect();
                entries.sort();
                (*label, entries)
            })
            .collect::<Vec<_>>()
    };
    let before = snapshot();
    let out = run(std::slice::from_ref(&binary), &root, 0o022);
    let expected: String = cases
        .iter()
        .map(|(label, _, _)| {
            format!(
                "{label}: ExistsError already exists\n\
{label} missing source: NotFoundError not found\n"
            )
        })
        .collect();
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(snapshot(), before, "content, identity, links and raw directory spellings are unchanged");
}

/// Darwin validates the source before inspecting an existing destination.
/// Missing sources stay NotFoundError for ordinary entries, dangling links,
/// directories and absent destinations, without changing any of those names.
#[cfg(target_os = "macos")]
#[test]
fn no_replace_missing_source_is_not_found_on_darwin() {
    let source = format!(
        "{NAME_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top", write: true)
  if d is IoError: return
  for name in ["file", "dangling", "dir", "absent"]:
    r <= d.rename("missing", name, noReplace: true)
    print(name + ": " + said(r))
  _ <= now d.close()
"#
    );
    same(
        "dir-rename-no-replace-missing-source",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            std::fs::write(top.join("file"), "original").unwrap();
            std::fs::hard_link(top.join("file"), root.join("saved-file")).unwrap();
            std::os::unix::fs::symlink("missing-referent", top.join("dangling")).unwrap();
            std::fs::create_dir(top.join("dir")).unwrap();
            std::fs::write(top.join("dir/inner"), "inner").unwrap();
        },
        |_| {
            "file: NotFoundError not found\ndangling: NotFoundError not found\n\
dir: NotFoundError not found\nabsent: NotFoundError not found\n"
                .to_string()
        },
        |root, _| {
            use std::os::unix::fs::MetadataExt;
            let top = root.join("top");
            assert_eq!(std::fs::read_to_string(top.join("file")).unwrap(), "original");
            let got = std::fs::symlink_metadata(top.join("file")).unwrap();
            let saved = std::fs::symlink_metadata(root.join("saved-file")).unwrap();
            assert_eq!((got.dev(), got.ino()), (saved.dev(), saved.ino()));
            assert_eq!(std::fs::read_link(top.join("dangling")).unwrap(), Path::new("missing-referent"));
            assert_eq!(std::fs::read_to_string(top.join("dir/inner")).unwrap(), "inner");
            let mut names: Vec<_> =
                std::fs::read_dir(top).unwrap().map(|entry| entry.unwrap().file_name()).collect();
            names.sort();
            assert_eq!(names, ["dangling", "dir", "file"].map(std::ffi::OsString::from));
        },
    );
}

/// The extra Darwin safety checks belong only to true: explicit false and
/// the omitted option must still perform a case-only rename, on both
/// case-sensitive and case-insensitive filesystems.
#[test]
fn a_dir_handle_default_and_false_still_rename_case() {
    let source = format!(
        "{NAME_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top", write: true)
  if d is IoError: return
  explicit <= d.rename("FalseCase", "falsecase", noReplace: false)
  print("false: " + said(explicit))
  defaulted <= d.rename("DefaultCase", "defaultcase")
  print("default: " + said(defaulted))
  _ <= now d.close()
"#
    );
    same(
        "dir-rename-case-default-false",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            for name in ["FalseCase", "DefaultCase"] {
                std::fs::write(top.join(name), name).unwrap();
                std::fs::hard_link(top.join(name), root.join(format!("saved-{name}"))).unwrap();
            }
        },
        |_| "false: ok\ndefault: ok\n".to_string(),
        |root, _| {
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::fs::MetadataExt;
            let top = root.join("top");
            let mut names: Vec<_> = std::fs::read_dir(&top)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().as_bytes().to_vec())
                .collect();
            names.sort();
            assert_eq!(names, vec![b"defaultcase".to_vec(), b"falsecase".to_vec()]);
            for (name, original) in [("falsecase", "FalseCase"), ("defaultcase", "DefaultCase")] {
                assert_eq!(std::fs::read_to_string(top.join(name)).unwrap(), original);
                let got = std::fs::symlink_metadata(top.join(name)).unwrap();
                let saved = std::fs::symlink_metadata(root.join(format!("saved-{original}"))).unwrap();
                assert_eq!((got.dev(), got.ino()), (saved.dev(), saved.ino()), "{name}: identity");
            }
        },
    );
}

/// No-replace keeps the single-name, writable and live-handle checks.
/// Invalid input changes neither the source nor any destination.
#[test]
fn no_replace_keeps_the_directory_handle_checks() {
    let source = format!(
        "{NAME_HELPERS}{}",
        r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top", write: true)
  if d is IoError: return
  for name in ["", ".", "..", "/", root + "/abs", "x/", "x/y"]:
    from <= d.rename(name, "target", noReplace: true)
    print("from: " + said(from))
    to <= d.rename("source", name, noReplace: true)
    print("to: " + said(to))
  _ <= now d.close()
  closed <= d.rename("source", "target", noReplace: true)
  print("closed: " + said(closed))
  ro <= fs.openDir(root + "/top")
  if ro is IoError: return
  readonly <= ro.rename("source", "target", noReplace: true)
  print("read-only: " + said(readonly))
  _ <= now ro.close()
"#
    );
    same(
        "dir-rename-no-replace-checks",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("top")).unwrap();
            std::fs::write(root.join("top/source"), "source").unwrap();
        },
        |_| {
            format!(
                "{}closed: ClosedError the directory handle is closed\n\
read-only: InvalidError the directory handle is read-only\n",
                "from: InvalidError not a single name\nto: InvalidError not a single name\n".repeat(7)
            )
        },
        |root, _| {
            assert_eq!(std::fs::read_to_string(root.join("top/source")).unwrap(), "source");
            assert_eq!(std::fs::read_dir(root.join("top")).unwrap().count(), 1);
            assert_eq!(std::fs::read_dir(root).unwrap().count(), 1);
        },
    );
}

/// Renaming the held parent and putting a fresh directory at its old
/// path cannot redirect either form of rename to that replacement.
#[test]
fn no_replace_renames_in_the_held_parent_after_its_path_is_swapped() {
    let source = format!(
        "{NAME_HELPERS}{}",
        r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top", write: true)
  if d is IoError: return
  _ <= fs.rename(root + "/top", root + "/moved")
  _ <= fs.makeDir(root + "/top", mode: 0o755)
  for name in ["source", "keep", "existing", "replace", "target"]:
    _ <= fs.writeText(root + "/top/" + name, "replacement " + name)
  moved <= d.rename("source", "absent", noReplace: true)
  print("absent: " + said(moved))
  refused <= d.rename("keep", "existing", noReplace: true)
  print("existing: " + said(refused))
  replaced <= d.rename("replace", "target", noReplace: false)
  print("false: " + said(replaced))
  _ <= now d.close()
"#
    );
    same(
        "dir-rename-no-replace-held",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("top")).unwrap();
            for name in ["source", "keep", "existing", "replace", "target"] {
                std::fs::write(root.join("top").join(name), name).unwrap();
            }
        },
        |_| "absent: ok\nexisting: ExistsError already exists\nfalse: ok\n".to_string(),
        |root, _| {
            for name in ["source", "keep", "existing", "replace", "target"] {
                assert_eq!(
                    std::fs::read_to_string(root.join("top").join(name)).unwrap(),
                    format!("replacement {name}"),
                    "the replacement parent is untouched: {name}"
                );
            }
            assert!(!root.join("top/absent").exists());
            for (name, contents) in
                [("absent", "source"), ("keep", "keep"), ("existing", "existing"), ("target", "replace")]
            {
                assert_eq!(std::fs::read_to_string(root.join("moved").join(name)).unwrap(), contents);
            }
            assert!(!root.join("moved/source").exists());
            assert!(!root.join("moved/replace").exists());
        },
    );
}

/// A rename over an existing name replaces it in one step: a reader that
/// opens the name again and again, while the program renames a new file
/// over it 500 times, always finds a whole file there, the old one or the
/// new one, never no file. After it the source name is gone and the target
/// holds the last file.
#[test]
fn a_rename_over_a_name_never_leaves_it_missing() {
    if !native_files() {
        eprintln!("rename: skipped: the native file handle does not build on this target");
        return;
    }
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  let i = 0
  let failed = 0
  while i < 500:
    w <= fs.writeText(root + \"/top/tmp\", i.text())
    if w is IoError: now failed = failed.add(1, saturate)
    r <= d.rename(\"tmp\", \"target\")
    if r is IoError:
      print(\"rename \" + i.text() + \": \" + said(r))
      now failed = failed.add(1, saturate)
    now i = i.add(1, saturate)
  now d.close()
  print(\"failed: \" + failed.text())
"
    );
    let binary = build_native("rename-swap", &source);
    let root = fresh("rename-swap-Native");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::fs::write(top.join("target"), "start").unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = {
        let stop = stop.clone();
        let target = top.join("target");
        std::thread::spawn(move || {
            let mut reads = 0u64;
            while !stop.load(Ordering::SeqCst) {
                match std::fs::read_to_string(&target) {
                    Ok(text) => {
                        assert!(text == "start" || text.parse::<u32>().is_ok(), "a torn file: {text:?}")
                    }
                    Err(e) => panic!("the target was missing during a rename: {e}"),
                }
                reads += 1;
            }
            reads
        })
    };
    let out = run(std::slice::from_ref(&binary), &root, 0o022);
    stop.store(true, Ordering::SeqCst);
    let reads = reader.join().expect("the reader always found the target");
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(text(&out.stdout), "failed: 0\n");
    assert!(reads > 0, "the reader read");
    assert_eq!(std::fs::read_to_string(top.join("target")).unwrap(), "499");
    assert!(std::fs::symlink_metadata(top.join("tmp")).is_err(), "the source name is gone");
}

/// Runs `command` with no input, failing after 30 seconds, as `run` does.
#[cfg(target_os = "linux")]
fn run_command(mut command: Command) -> Output {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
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

/// `command` with a seccomp filter of its own, set before it starts, that
/// fails system call `call` with `errno` and runs every other, as
/// tests/os_sandbox.rs's `refusing` does. The filter holds on each of the
/// program's threads, its I/O threads too.
#[cfg(target_os = "linux")]
fn refusing(mut command: Command, call: u32, errno: u32) -> Command {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    let filter = [
        SockFilter { code: 0x20, jt: 0, jf: 0, k: 0 },
        SockFilter { code: 0x15, jt: 0, jf: 1, k: call },
        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x0005_0000 | errno },
        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x7fff_0000 },
    ];
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // two prctl calls on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            // PR_SET_NO_NEW_PRIVS, then PR_SET_SECCOMP with a filter.
            if prctl(38, 1u64, 0u64, 0u64, 0u64) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let program = SockFprog { len: filter.len() as u16, filter: filter.as_ptr() };
            if prctl(22, 2u64, &program as *const SockFprog) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// The system calls the native `rename` and `remove` make: renameat2(2)
/// with no flags, which is renameat(2), and unlinkat(2), by their numbers
/// on x86_64 and arm64.
#[cfg(target_os = "linux")]
fn rename_call() -> u32 {
    syscall_numbers::renameat2()
}

#[cfg(target_os = "linux")]
fn unlink_call() -> u32 {
    syscall_numbers::unlinkat()
}

/// The uncertain contract: when renameat(2) or unlinkat(2) itself fails
/// with EIO or EINTR, the name may or may not have changed, so the call is
/// an `UncertainError` ("uncertain: " and the errno's text), never retried:
/// here the filter fails each such call, so a retry would never end, and
/// the harness's 30 seconds would stop it. Every other errno is a definite
/// failure with its own member: ENOSPC is `OtherIoError`, EACCES and EPERM
/// `PermissionError`, and ENOMEM, which no member names, is `OtherIoError`
/// with its errno named. Linux only, where a seccomp filter can fail one call.
#[cfg(target_os = "linux")]
#[test]
fn rename_and_remove_are_uncertain_only_on_eio_and_eintr() {
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  m <= d.remove(\"a\")
  print(\"remove: \" + said(m))
  r <= d.rename(\"b\", \"z\")
  print(\"rename: \" + said(r))
  now d.close()
"
    );
    let binary = build_native("uncertain", &source);
    let renamed_eio = "remove: ok\nrename: UncertainError uncertain: input/output error (EIO)\n";
    let removed_eio = "remove: UncertainError uncertain: input/output error (EIO)\nrename: ok\n";
    let cases: [(&str, u32, u32, &str); 12] = [
        ("rename EIO", rename_call(), 5, renamed_eio),
        (
            "rename EINTR",
            rename_call(),
            4,
            "remove: ok\nrename: UncertainError uncertain: interrupted system call (EINTR)\n",
        ),
        (
            "rename ENOSPC",
            rename_call(),
            28,
            "remove: ok\nrename: OtherIoError I/O failed: no space left on device (ENOSPC)\n",
        ),
        ("rename EACCES", rename_call(), 13, "remove: ok\nrename: PermissionError permission denied\n"),
        ("rename EXDEV", rename_call(), 18, "remove: ok\nrename: CrossDeviceError on another file system\n"),
        // EDQUOT, EEXIST and an errno the table doesn't name.
        (
            "rename EDQUOT",
            rename_call(),
            122,
            "remove: ok\nrename: OtherIoError I/O failed: disk quota exceeded (EDQUOT)\n",
        ),
        ("rename EEXIST", rename_call(), 17, "remove: ok\nrename: ExistsError already exists\n"),
        (
            "remove ENOMEM",
            unlink_call(),
            12,
            "remove: OtherIoError I/O failed: cannot allocate memory (ENOMEM)\nrename: ok\n",
        ),
        ("remove EIO", unlink_call(), 5, removed_eio),
        (
            "remove EINTR",
            unlink_call(),
            4,
            "remove: UncertainError uncertain: interrupted system call (EINTR)\nrename: ok\n",
        ),
        ("remove EPERM", unlink_call(), 1, "remove: PermissionError permission denied\nrename: ok\n"),
        (
            "remove EROFS",
            unlink_call(),
            30,
            "remove: OtherIoError I/O failed: read-only file system (EROFS)\nrename: ok\n",
        ),
    ];
    for (name, call, errno, expected) in cases {
        let root = fresh("uncertain-Native");
        dir_fixture(&root);
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear();
        let out = run_command(refusing(command, call, errno));
        assert_eq!(text(&out.stdout), expected, "{name}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{name}: exit status");
        // The filter fails the call before the kernel runs it, so the name
        // is as it was, whatever the error says.
        let top = root.join("top");
        if call == rename_call() {
            assert!(top.join("b").exists() && !top.join("z").exists(), "{name}: b not renamed");
        } else {
            assert!(top.join("a").exists(), "{name}: a not removed");
        }
    }
}

/// Inject errors into RENAME_NOREPLACE itself. Any renameat2 with flags
/// other than 1 kills the child, so an unsupported operation cannot fall
/// back to the replacing flags-0 call and still pass. Repeated EIO/EINTR
/// stay failures too: an unbounded retry loop reaches the harness's
/// 30-second bound. This filter does not count a bounded number of retries.
#[cfg(target_os = "linux")]
#[test]
fn no_replace_rename_maps_errors_without_a_replacing_fallback() {
    let source = format!(
        "{HELPERS}{}",
        r#"fn result(r: null | IoError) -> str:
  if r is UncertainError: return "UncertainError"
  if r is UnsupportedError: return "UnsupportedError"
  if r is ExistsError: return "ExistsError"
  if r is IoError: return "unexpected: " + r.message
  "ok"

fn main[fs, args, log]():
  d <= fs.openDir(rootOf(), write: true)
  if d is IoError:
    print("openDir: " + d.message)
    return
  r <= d.rename("source", "target", noReplace: true)
  print(result(r))
  _ <= now d.close()
"#
    );
    let binary = build_native("dir-rename-no-replace-errno", &source);
    for (name, errno, expected) in [
        ("EIO", 5, "UncertainError"),
        ("EINTR", 4, "UncertainError"),
        ("ENOTSUP", 95, "UnsupportedError"),
        ("ENOSYS", 38, "UnsupportedError"),
        ("EINVAL", 22, "UnsupportedError"),
        ("EEXIST", 17, "ExistsError"),
    ] {
        let root = fresh(&format!("dir-rename-no-replace-{name}"));
        std::fs::write(root.join("source"), "source").unwrap();
        // The target is absent, so a userspace existence precheck cannot
        // return ExistsError without reaching the injected syscall.
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear();
        let filter = vec![
            (0x20, 0, 0, 0), // seccomp_data.nr
            (0x15, 0, 4, rename_call()),
            (0x20, 0, 0, 16 + 4 * 8),  // args[4], renameat2's flags
            (0x15, 1, 0, 1),           // RENAME_NOREPLACE only
            (0x06, 0, 0, 0x8000_0000), // SECCOMP_RET_KILL_PROCESS
            (0x06, 0, 0, 0x0005_0000 | errno),
            (0x06, 0, 0, 0x7fff_0000),
        ];
        let out = run_command(under_filter(command, filter));
        assert_eq!(out.status.code(), Some(0), "{name}: no fallback: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), format!("{expected}\n"), "{name}");
        assert_eq!(text(&out.stderr), "", "{name}");
        assert_eq!(std::fs::read(root.join("source")).unwrap(), b"source", "{name}");
        assert!(std::fs::symlink_metadata(root.join("target")).is_err(), "{name}: target stays absent");
    }
}

/// The label is mandatory when the third argument is supplied, and its
/// value is bool, not an integer or string. Directory handles remain
/// native-only even in a function that receives one rather than opens it.
#[test]
fn no_replace_rename_checks_its_label_type_and_node_target() {
    let dir = fresh("dir-rename-no-replace-check");
    // The parser cannot reserve the third argument of every method named
    // rename: only a DirHandle's third argument requires noReplace:.
    let own = dir.join("own-rename.lsc");
    std::fs::write(
        &own,
        "struct Renamer:\n  fn rename(self, a: int, b: int, c: int, d: int) -> int: c\n\
         fn main():\n  r = Renamer()\n  _ = r.rename(1, 2, 3, 4)\n",
    )
    .unwrap();
    let checked = lsc(&["check", "--dev", own.to_str().unwrap()]);
    assert!(checked.status.success(), "own rename: {}", text(&checked.stderr));
    for (name, call, expected) in [
        ("unlabelled", "d.rename(\"a\", \"b\", true)", "noReplace"),
        ("wrong-label", "d.rename(\"a\", \"b\", replace: true)", "unexpected argument label `replace`"),
        ("int", "d.rename(\"a\", \"b\", noReplace: 1)", "bool"),
        ("string", "d.rename(\"a\", \"b\", noReplace: \"true\")", "bool"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!("fn move(d: DirHandle):\n  _ <= {call}\nfn main(): pass\n");
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: checker accepted:\n{source}");
        assert!(text(&out.stderr).contains(expected), "{name}: {}", text(&out.stderr));
    }
    for (name, call) in [
        ("default", "_ <= d.rename(\"a\", \"b\")"),
        ("true", "_ <= d.rename(\"a\", \"b\", noReplace: true)"),
        ("false", "_ <= d.rename(\"a\", \"b\", noReplace: false)"),
        ("dynamic", "_ <= d.rename(\"a\", \"b\", noReplace: flag)"),
        ("task", "t = task d.rename(\"a\", \"b\", noReplace: flag)\n  _ <= t"),
    ] {
        let src = dir.join(format!("node-{name}.lsc"));
        let caps = if name == "task" { "[task]" } else { "" };
        let source = format!("fn move{caps}(d: DirHandle, flag: bool):\n  {call}\nfn main(): pass\n");
        std::fs::write(&src, &source).unwrap();
        let check = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(check.status.success(), "{name}: native check: {}", text(&check.stderr));
        let script = dir.join(format!("node-{name}.mjs"));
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
        assert!(!out.status.success(), "{name}: DirHandle.rename built for node");
        let expected = if name == "task" {
            "`task` on method `DirHandle.rename`: not yet on the node target"
        } else {
            "`d.rename` is native only: node has no openat call"
        };
        assert!(text(&out.stderr).contains(expected), "{name}: {}", text(&out.stderr));
        assert!(!script.exists(), "{name}: node build wrote a script");
    }
}

/// A name that is not valid UTF-8 fails `d.list()` as it fails `fs.list`,
/// an `InvalidDataError`, "a name is not UTF-8", never U+FFFD. Linux
/// only: APFS refuses such a name.
#[cfg(target_os = "linux")]
#[test]
fn list_names_follow_fs_list() {
    use std::os::unix::ffi::OsStrExt;
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: false)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  held <= d.list()
  whole <= fs.list(root + \"/top\")
  print(names(held))
  print((names(held) == names(whole)).text())
  now d.close()
"
    );
    // The tree holds a file whose name is not UTF-8, one of the kinds that
    // left run folders stuck: the test removes its tree itself,
    // on a failure too.
    let removed = removed_dirs::RemovedDirs::default();
    same(
        "dir-list-utf8",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            removed.add(root);
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            std::fs::write(top.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "").unwrap();
            std::fs::write(top.join("Z"), "").unwrap();
            std::fs::write(top.join("a"), "").unwrap();
        },
        |_| "InvalidDataError a name is not UTF-8\ntrue\n".to_string(),
        |_, _| {},
    );
    removed.check();
}

/// `d.makeDir` with a mode that leaves out the owner's read bit makes the
/// directory and then cannot open it (EACCES): `the directory was made,
/// but could not be opened`, a `PermissionError`, never a plain
/// `permission denied` that reads as if nothing was made. The directory
/// stays. Not as root, which opens it anyway.
#[test]
fn a_made_directory_that_cannot_be_opened_says_so() {
    let uid = Command::new("id").arg("-u").output().unwrap();
    if text(&uid.stdout).trim() == "0" {
        eprintln!("makeDir unreadable: skipped: root opens a directory whatever its mode");
        return;
    }
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  made <= d.makeDir(\"noread\", mode: 0o300)
  if made is IoError:
    print(\"makeDir: \" + member(made) + \" \" + made.message)
  else:
    print(\"makeDir: opened\")
    now made.close()
  now d.close()
"
    );
    same(
        "dir-made-unreadable",
        &source,
        &[Mode::Native],
        0o022,
        |root| std::fs::create_dir(root.join("top")).unwrap(),
        |_| "makeDir: PermissionError the directory was made, but could not be opened\n".to_string(),
        |root, _| {
            let made = root.join("top").join("noread");
            assert!(made.is_dir(), "the directory stays");
            assert_eq!(mode_bits(&made), 0o300);
        },
    );
}

/// `d.makeDir` whose openat after the mkdirat fails with an errno other
/// than EACCES or EPERM, here EMFILE once the program holds every
/// descriptor its limit allows, is an `OtherIoError`, "the directory was
/// made, but opening it failed", never a `PermissionError`. The directory stays. Linux only, where the
/// test sets the limit.
#[cfg(target_os = "linux")]
#[test]
fn a_made_directory_with_no_descriptor_left_says_so() {
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  mut held: List<FileHandle> = []
  let n = 0
  while n < 4096:
    f <= fs.open(rootOf() + \"/top/f\")
    if f is IoError: break
    now held.push(f)
    now n = n + 1
  made <= d.makeDir(\"full\", mode: 0o755)
  if made is IoError:
    print(\"makeDir: \" + member(made) + \" \" + made.message)
  else:
    print(\"makeDir: opened\")
  print((held.length() > 0).text())
"
    );
    let binary = build_native("dir-made-no-fd", &source);
    let root = fresh("dir-made-no-fd");
    std::fs::create_dir(root.join("top")).unwrap();
    std::fs::write(root.join("top").join("f"), "x").unwrap();
    let mut command = Command::new(&binary);
    command.arg(&root).current_dir(&root).env_clear();
    let out = run_command(few_descriptors(command, 64));
    assert_eq!(
        text(&out.stdout),
        "makeDir: OtherIoError the directory was made, but opening it failed\ntrue\n",
        "standard output (stderr: {})",
        text(&out.stderr)
    );
    assert!(root.join("top").join("full").is_dir(), "the directory stays");
}

/// `command` with its open-file limit, RLIMIT_NOFILE, set to `n`.
#[cfg(target_os = "linux")]
fn few_descriptors(mut command: Command, n: u64) -> Command {
    use std::os::unix::process::CommandExt;
    /// `struct rlimit`, as tests/support/workers.rs declares it, so the
    /// two `setrlimit` declarations agree (`clashing_extern_declarations`).
    #[repr(C)]
    struct Rlimit {
        current: u64,
        max: u64,
    }
    unsafe extern "C" {
        fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }
    let limit = Rlimit { current: n, max: n };
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // one setrlimit call on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            // RLIMIT_NOFILE is 7 on Linux.
            if setrlimit(7, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

// Held identity, close results and directory handles (docs/file-handle.md,
// "Held identity", "Closing" and "Directory handles"): what a credential
// receiver needs, each read from a descriptor the program
// holds, never by resolving a path again.

const INFO_HELPERS: &str = r#"fn shownInfo(r: FileInfo | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: r.kind + " " + r.mode.text() + " size " + r.size.text() + " links " + r.links.text()

fn sameFile(a: FileInfo, b: FileInfo) -> bool:
  a.device == b.device and a.inode == b.inode

fn kindOf(e: IoError) -> str:
  if e:
    | is UncertainError: "uncertain"
    | is OtherIoError: "other"
    | is ClosedError: "closed"
    | is InvalidError: "invalid"
    | is ExistsError: "exists"
    | is IsLinkError: "isLink"
    | is NotDirError: "notDir"
    | is IsDirError: "isDir"
    | is NotFoundError: "notFound"
    | is PermissionError: "permission"
    | is SandboxError: "sandbox"
    | else: "another"

"#;

const DIR_HELPERS: &str = r#"fn openedDir(r: DirHandle | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: "ok"

"#;

/// The metadata the test itself reads of `path`, without following a
/// link: uid, gid, link count, ctime and mtime in nanoseconds, device and
/// inode, as `f.info()` must give them.
fn identity_line(path: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).unwrap();
    let ns = |s: i64, n: i64| s * 1_000_000_000 + n;
    format!(
        "{} {} {} {} {} {} {}",
        m.uid(),
        m.gid(),
        m.nlink(),
        ns(m.ctime(), m.ctime_nsec()),
        ns(m.mtime(), m.mtime_nsec()),
        m.dev(),
        m.ino()
    )
}

/// `f.info()` is `fstat` of the held descriptor: the same tuple as
/// `fs.info` of the path while the path names the file, and the held
/// file's still after its names go and a new file takes the path.
/// `fs.info` gives the four new fields too.
#[test]
fn info_reads_the_held_descriptor() {
    let source = format!(
        "{INFO_HELPERS}{}",
        r#"fn sameTuple(a: FileInfo, b: FileInfo) -> bool:
  (
    a.device == b.device
    and a.inode == b.inode
    and a.uid == b.uid
    and a.gid == b.gid
    and a.links == b.links
    and a.mode == b.mode
    and a.kind == b.kind
    and a.size == b.size
    and a.modifiedNs == b.modifiedNs
    and a.changedNs == b.changedNs
  )

fn main[fs, args, log]():
  d = rootOf()
  probe <= fs.open(d + "/probe")
  if probe is IoError:
    print("open probe: " + probe.message)
    return
  pi <= probe.info()
  if pi is FileInfo:
    print("probe: " + pi.uid.text() + " " + pi.gid.text() + " " + pi.links.text() + " " + pi.changedNs.text() + " " + pi.modifiedNs.text() + " " + pi.device.text() + " " + pi.inode.text())
    pp <= fs.info(d + "/probe")
    if pp is FileInfo: print("probe by path, the same tuple: " + sameTuple(pi, pp).text())
  _ <= now probe.close()
  f <= fs.open(d + "/db", write: true)
  if f is IoError:
    print("open: " + f.message)
    return
  a <= f.info()
  print("held: " + shownInfo(a))
  _ <= fs.chmod(d + "/db", mode: 0o600)
  b <= f.info()
  print("after a chmod by path: " + shownInfo(b))
  _ <= fs.remove(d + "/db")
  c <= f.info()
  print("after one name goes: " + shownInfo(c))
  _ <= fs.remove(d + "/alias")
  e <= f.info()
  print("after the last name goes: " + shownInfo(e))
  _ <= fs.writeText(d + "/db", "a new file, longer")
  g <= f.info()
  print("held, not the path: " + shownInfo(g))
  if a is FileInfo:
    if g is FileInfo: print("the same file held: " + sameFile(a, g).text())
    p <= fs.info(d + "/db")
    if p is FileInfo: print("the path is another file: " + (not sameFile(a, p)).text() + ", links " + p.links.text())
    print("changed at or after modified: " + (a.changedNs >= a.modifiedNs).text())
  listed <= fs.listInfo(d)
  if listed is IoError:
    print("listInfo: " + listed.message)
  else:
    for entry in listed:
      if entry.name == "probe": print("listInfo's links: " + entry.info.links.text())
  _ <= now f.close()
  h <= f.info()
  print("info after close: " + shownInfo(h))
"#
    );
    same_at(
        "held-info",
        &source,
        &MODES,
        0o022,
        |root| {
            std::fs::write(root.join("probe"), "probe").unwrap();
            std::fs::write(root.join("db"), "hello").unwrap();
            std::fs::hard_link(root.join("db"), root.join("alias")).unwrap();
            std::fs::set_permissions(root.join("db"), std::fs::Permissions::from_mode(0o640)).unwrap();
        },
        |root, _| {
            format!(
                "probe: {}\nprobe by path, the same tuple: true\nheld: file 416 size 5 links 2\n\
after a chmod by path: file 384 size 5 links 2\nafter one name goes: file 384 size 5 links 1\n\
after the last name goes: file 384 size 5 links 0\nheld, not the path: file 384 size 5 links 0\n\
the same file held: true\nthe path is another file: true, links 1\n\
changed at or after modified: true\nlistInfo's links: 1\ninfo after close: the file handle is closed\n",
                identity_line(&root.join("probe"))
            )
        },
        |root, mode| {
            assert_eq!(std::fs::read(root.join("db")).unwrap(), b"a new file, longer", "{mode:?}");
        },
    );
}

/// A waited close gives the close's own result; a second close gives
/// null; `!` passes a failure up; `_ <=` drops it on purpose; and a bare
/// `now f.close()` statement still compiles and drops it, as before.
#[test]
fn a_waited_close_gives_its_result() {
    let source = format!(
        "{INFO_HELPERS}{}",
        r#"fn closeAndPass[fs](path: str) -> null | IoError:
  f <= fs.open(path, write: true, create: true)
  h = f!
  await h.writeAt(0, "x".bytes())!
  await now h.close()!
  await now h.close()!
  null

fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + "/db", write: true, create: true)
  if f is IoError:
    print("open: " + f.message)
    return
  _ <= f.writeAt(0, "abc".bytes())
  closed <= now f.close()
  print("waited close: " + done(closed))
  again <= now f.close()
  print("second close: " + done(again))
  after <= f.info()
  print("info after close: " + shownInfo(after))
  if after is IoError: print("kind: " + kindOf(after))
  passed <= closeAndPass(d + "/other")
  print("passed up: " + done(passed))
  g <= fs.open(d + "/db")
  if g is FileHandle:
    _ <= now g.close()
    s <= g.size()
    if s is IoError: print("dropped on purpose: " + s.message)
  h <= fs.open(d + "/db")
  if h is FileHandle:
    now h.close()
    s <= h.size()
    if s is IoError: print("bare close: " + s.message)
"#
    );
    same(
        "close-result",
        &source,
        &MODES,
        0o022,
        |_| {},
        |_| {
            "waited close: ok\nsecond close: ok\ninfo after close: the file handle is closed\nkind: closed\n\
passed up: ok\ndropped on purpose: the file handle is closed\nbare close: the file handle is closed\n"
                .to_string()
        },
        |root, mode| {
            assert_eq!(std::fs::read(root.join("db")).unwrap(), b"abc", "{mode:?}");
            assert_eq!(std::fs::read(root.join("other")).unwrap(), b"x", "{mode:?}");
        },
    );
}

/// A waited close while other tasks' reads run on the handle waits for
/// them, then closes: each read is whole, or `the file handle is closed`
/// for one that had not started.
#[test]
fn a_waited_close_waits_for_running_operations() {
    let source = r#"fn main[fs, args, log, task]():
  d = rootOf()
  f <= fs.open(d + "/big")
  if f is IoError:
    print("open: " + f.message)
    return
  mut running: List<Task<Bytes | IoError>> = []
  for at in [0, 1, 2, 3, 4, 5, 6, 7]:
    now running.push(task f.readAt(at, 4194304))
  closed <= now f.close()
  print("close: " + done(closed))
  let whole = true
  for t in running:
    r <= t
    if r is Bytes and r.length() != 4194304: now whole = false
    if r is IoError and r.message != "the file handle is closed": now whole = false
  print("each read whole or closed: " + whole.text())
"#;
    same(
        "close-running",
        source,
        &MODES,
        0o022,
        |root| std::fs::write(root.join("big"), vec![7u8; 4194312]).unwrap(),
        |_| "close: ok\neach read whole or closed: true\n".to_string(),
        |_, _| {},
    );
}

/// While the process holds a POSIX lock on the file, the real close(2)
/// waits for the last unlock ("Native", item 5), so a waited close says
/// so rather than claim a close that has not happened. Native only: node
/// has no lock.
#[test]
fn a_waited_close_under_a_process_lock_says_so() {
    let source = format!(
        "{INFO_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + "/db", write: true, create: true)
  if f is IoError:
    print("open: " + f.message)
    return
  got <= f.lock(0, 1, shared: false)
  if got is bool: print("lock: " + got.text())
  closed <= now f.close()
  print("close with a lock held: " + done(closed))
  if closed is IoError: print("kind: " + kindOf(closed))
  again <= now f.close()
  print("second close: " + done(again))
"#
    );
    same(
        "close-locked",
        &source,
        &[Mode::Native],
        0o022,
        |_| {},
        |_| {
            "lock: true\nclose with a lock held: the close waits for this process's locks on the file\n\
kind: other\nsecond close: ok\n"
                .to_string()
        },
        |_, _| {},
    );
}

/// `command` under a seccomp filter that fails, with EINTR and without
/// running it, every openat with O_EXCL in its flags and every mkdirat.
#[cfg(target_os = "linux")]
fn exclusive_creates_interrupted(command: Command) -> Command {
    let (openat, mkdirat) = (syscall_numbers::openat(), syscall_numbers::mkdirat());
    let interrupted = 0x0005_0000 | 4;
    under_filter(
        command,
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, openat),
            // The flags, openat's third argument: its low word.
            (0x20, 0, 0, 32),
            (0x45, 0, 3, 0o200),
            (0x06, 0, 0, interrupted),
            (0x15, 0, 1, mkdirat),
            (0x06, 0, 0, interrupted),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    )
}

/// A close's error reaches the program: EIO and EINTR are
/// `UncertainError` (the descriptor is gone, and whether the data landed
/// is unknown), ENOSPC and EDQUOT `OtherIoError` with the errno named,
/// for a file and a directory handle alike. EINTR is never retried: the
/// filter fails every close with it, so a retry would never end. Linux
/// native only, where seccomp can fail the call.
#[cfg(target_os = "linux")]
#[test]
fn a_close_error_reaches_the_program() {
    let source = format!(
        "{HELPERS}{INFO_HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + "/db", write: true, create: true)
  if f is IoError:
    print("open: " + f.message)
    return
  w <= f.writeAt(0, "x".bytes())
  print("write: " + done(w))
  closed <= now f.close()
  print("close: " + done(closed))
  if closed is IoError: print("kind: " + kindOf(closed))
  again <= now f.close()
  print("second close: " + done(again))
  s <= f.size()
  if s is IoError: print("after: " + s.message)
  dir <= fs.openDir(d)
  print("openDir: " + openedDir(dir))
  if dir is DirHandle:
    dc <= now dir.close()
    print("directory close: " + done(dc))
    if dc is IoError: print("directory kind: " + kindOf(dc))
"#
    );
    let binary = build_native("close-error", &source);
    for (errno, message, kind) in [
        (5, "uncertain: input/output error (EIO)", "uncertain"),
        (4, "uncertain: interrupted system call (EINTR)", "uncertain"),
        (28, "I/O failed: no space left on device (ENOSPC)", "other"),
        (122, "I/O failed: disk quota exceeded (EDQUOT)", "other"),
    ] {
        let root = fresh(&format!("close-error-{errno}"));
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear().stdin(Stdio::null());
        let child =
            closes_fail(command, errno).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let pid = child.id();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(child.wait_with_output().unwrap());
        });
        let out = match receive.recv_timeout(Duration::from_secs(30)) {
            Ok(out) => out,
            Err(_) => {
                let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
                panic!("errno {errno}: took longer than 30 seconds (a close retried?)");
            }
        };
        assert_eq!(
            text(&out.stdout),
            format!(
                "write: ok\nclose: {message}\nkind: {kind}\nsecond close: ok\nafter: the file handle is closed\n\
openDir: ok\ndirectory close: {message}\ndirectory kind: {kind}\n"
            ),
            "errno {errno} (stderr: {})",
            text(&out.stderr)
        );
    }
}

/// An exclusive create and a makeDir that EINTR interrupts are
/// `UncertainError`, never retried: a retry could meet the name the first
/// try made and say `already exists` for a file this call made. The
/// filter interrupts every such call, so a retry would never end; a
/// create that is not exclusive still opens. Linux native only, where
/// seccomp can fail the call.
#[cfg(target_os = "linux")]
#[test]
fn an_interrupted_exclusive_create_is_uncertain() {
    let source = format!(
        "{HELPERS}{INFO_HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  o <= fs.openDir(rootOf(), write: true)
  if o is IoError:
    print("openDir: " + o.message)
    return
  made <= o.open("new", write: true, create: true, exclusive: true, mode: 0o600)
  print("exclusive: " + opened(made))
  if made is IoError: print("kind: " + kindOf(made))
  if made is FileHandle: _ <= now made.close()
  md <= o.makeDir("m", mode: 0o700)
  print("makeDir: " + openedDir(md))
  if md is IoError: print("kind: " + kindOf(md))
  if md is DirHandle: _ <= now md.close()
  plain <= o.open("plain", write: true, create: true)
  print("not exclusive: " + opened(plain))
  if plain is FileHandle: _ <= now plain.close()
  _ <= now o.close()
"#
    );
    let binary = build_native("exclusive-eintr", &source);
    let root = fresh("exclusive-eintr");
    let mut command = Command::new(&binary);
    command.arg(&root).current_dir(&root).env_clear().stdin(Stdio::null());
    let child =
        exclusive_creates_interrupted(command).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds (an exclusive create retried?)");
        }
    };
    let uncertain = "uncertain: interrupted system call (EINTR)";
    assert_eq!(
        text(&out.stdout),
        format!(
            "exclusive: {uncertain}\nkind: uncertain\nmakeDir: {uncertain}\nkind: uncertain\nnot exclusive: ok\n"
        ),
        "stderr: {}",
        text(&out.stderr)
    );
    assert!(!root.join("new").exists() && !root.join("m").exists(), "the filter ran neither call");
    assert!(root.join("plain").exists());
}

/// A directory handle opens, makes and reads names relative to the
/// directory it holds: one name each, never followed, never a path.
/// Native only: node has no openat.
#[test]
fn a_directory_handle_works_relative_to_itself() {
    let source = format!(
        "{INFO_HELPERS}{DIR_HELPERS}{}",
        r#"fn tryFile[log](label: str, r: FileHandle | IoError):
  print(label + ": " + opened(r))
  if r is FileHandle:
    page <= r.readAt(0, 64)
    if page is Bytes: print(label + " reads: " + page.hex())
    _ <= now r.close()

fn main[fs, args, log]():
  d = rootOf()
  opened_a <= fs.openDir(d + "/a")
  if opened_a is IoError:
    print("openDir: " + opened_a.message)
    return
  a = opened_a
  ix <= a.infoAt("x")
  x <= a.open("x")
  if x is FileHandle:
    xi <= x.info()
    if xi is FileInfo and ix is FileInfo: print("infoAt is the file held: " + sameFile(xi, ix).text())
  await tryFile("x", x)
  for name in ["link", "dangling", "sub", "fifo", "missing", "", ".", "..", "sub/../x", "/x", "x/"]:
    r <= a.open(name)
    print("open " + name + ": " + opened(r))
    if r is IoError: print("  kind: " + kindOf(r))
    if r is FileHandle: _ <= now r.close()
  w <= a.open("x", write: true)
  print("open to write through a read-only handle: " + opened(w))
  for name in ["sub", "dlink", "x", "missing", "..", "."]:
    r <= a.openDir(name)
    print("openDir " + name + ": " + openedDir(r))
    if r is DirHandle: _ <= now r.close()
  il <= a.infoAt("link")
  if il is FileInfo: print("infoAt a link: " + il.kind)
  im <= a.infoAt("missing")
  print("infoAt missing: " + shownInfo(im))
  id <= a.info()
  pd <= fs.info(d + "/a")
  if id is FileInfo and pd is FileInfo: print("info is the directory held: " + sameFile(id, pd).text() + " " + id.kind)
  opened_w <= fs.openDir(d + "/a", write: true)
  if opened_w is IoError:
    print("openDir to write: " + opened_w.message)
    return
  wa = opened_w
  c <= wa.open("new", write: true, create: true, exclusive: true, mode: 0o660)
  print("exclusive create: " + opened(c))
  if c is FileHandle:
    _ <= c.writeAt(0, "made".bytes())
    ci <= c.info()
    if ci is FileInfo: print("its mode, exact past the umask: " + ci.mode.text())
    _ <= now c.close()
  again <= wa.open("new", write: true, create: true, exclusive: true, mode: 0o600)
  print("exclusive create again: " + opened(again))
  for name in ["link", "dangling", "sub", "x"]:
    r <= wa.open(name, write: true, create: true, exclusive: true, mode: 0o600)
    print("exclusive create over " + name + ": " + opened(r))
  plain <= wa.open("plain", write: true, create: true)
  if plain is FileHandle:
    pi <= plain.info()
    if pi is FileInfo: print("create, no mode: " + pi.mode.text())
    _ <= now plain.close()
  over <= wa.open("link", write: true, create: true)
  print("create through a link: " + opened(over))
  kept <= wa.open("x", write: true, create: true)
  await tryFile("create of an existing file", kept)
  md <= wa.makeDir("made", mode: 0o750)
  print("makeDir: " + openedDir(md))
  if md is DirHandle:
    mi <= md.info()
    if mi is FileInfo:
      print("made: " + mi.kind + " " + mi.mode.text())
      mn <= wa.infoAt("made")
      if mn is FileInfo: print("made is held: " + sameFile(mi, mn).text())
    inner <= md.open("inner", write: true, create: true, exclusive: true, mode: 0o600)
    print("create inside the made directory: " + opened(inner))
    if inner is FileHandle: _ <= now inner.close()
    _ <= now md.close()
  for name in ["made", "link", "x"]:
    r <= wa.makeDir(name, mode: 0o700)
    print("makeDir over " + name + ": " + openedDir(r))
  ro <= a.makeDir("m2", mode: 0o700)
  print("makeDir through a read-only handle: " + openedDir(ro))
  synced <= wa.sync()
  print("sync: " + done(synced))
  if ix is FileInfo:
    u = ix.uid
    g = ix.gid
    if u <= 4294967294:
      if g <= 4294967294:
        owned <= wa.open("owned", write: true, create: true, exclusive: true, mode: 0o600, owner: u, group: g)
        print("create with its owner and group: " + opened(owned))
        if owned is FileHandle:
          oi <= owned.info()
          if oi is FileInfo: print("owned by them: " + (oi.uid == ix.uid and oi.gid == ix.gid).text())
          _ <= now owned.close()
  ac <= now a.close()
  print("close: " + done(ac))
  after <= a.open("x")
  print("open after close: " + opened(after))
  ac2 <= now a.close()
  print("second close: " + done(ac2))
  _ <= now wa.close()
"#
    );
    same(
        "dir-relative",
        &source,
        &[Mode::Native],
        0o027,
        |root| {
            let a = root.join("a");
            std::fs::create_dir(&a).unwrap();
            std::fs::write(a.join("x"), "in").unwrap();
            std::fs::create_dir(a.join("sub")).unwrap();
            std::os::unix::fs::symlink("x", a.join("link")).unwrap();
            std::os::unix::fs::symlink("sub", a.join("dlink")).unwrap();
            std::os::unix::fs::symlink("nowhere", a.join("dangling")).unwrap();
            let status = Command::new("mkfifo").arg(a.join("fifo")).status().unwrap();
            assert!(status.success(), "mkfifo");
        },
        |_| {
            "infoAt is the file held: true\nx: ok\nx reads: 696e\n\
open link: is a symbolic link\n  kind: isLink\nopen dangling: is a symbolic link\n  kind: isLink\n\
open sub: is a directory\n  kind: isDir\nopen fifo: not a regular file\n  kind: invalid\n\
open missing: not found\n  kind: notFound\nopen : not a single name\n  kind: invalid\n\
open .: not a single name\n  kind: invalid\nopen ..: not a single name\n  kind: invalid\n\
open sub/../x: not a single name\n  kind: invalid\nopen /x: not a single name\n  kind: invalid\n\
open x/: not a single name\n  kind: invalid\n\
open to write through a read-only handle: the directory handle is read-only\n\
openDir sub: ok\nopenDir dlink: not a directory\nopenDir x: not a directory\nopenDir missing: not found\n\
openDir ..: not a single name\nopenDir .: not a single name\n\
infoAt a link: link\ninfoAt missing: not found\ninfo is the directory held: true dir\n\
exclusive create: ok\nits mode, exact past the umask: 432\nexclusive create again: already exists\n\
exclusive create over link: already exists\nexclusive create over dangling: already exists\n\
exclusive create over sub: already exists\nexclusive create over x: already exists\n\
create, no mode: 416\ncreate through a link: is a symbolic link\n\
create of an existing file: ok\ncreate of an existing file reads: 696e\n\
makeDir: ok\nmade: dir 488\nmade is held: true\ncreate inside the made directory: ok\n\
makeDir over made: already exists\nmakeDir over link: already exists\nmakeDir over x: already exists\n\
makeDir through a read-only handle: the directory handle is read-only\nsync: ok\n\
create with its owner and group: ok\nowned by them: true\n\
close: ok\nopen after close: the directory handle is closed\nsecond close: ok\n"
                .to_string()
        },
        |root, mode| {
            let a = root.join("a");
            assert_eq!(std::fs::read(a.join("new")).unwrap(), b"made", "{mode:?}");
            assert_eq!(mode_bits(&a.join("new")), 0o660, "{mode:?}: mode: is exact");
            assert_eq!(mode_bits(&a.join("plain")), 0o640, "{mode:?}: 0644 less the umask");
            assert_eq!(mode_bits(&a.join("made")), 0o750, "{mode:?}");
            assert_eq!(mode_bits(&a.join("made/inner")), 0o600, "{mode:?}");
            assert_eq!(mode_bits(&a.join("owned")), 0o600, "{mode:?}");
            assert_eq!(std::fs::read(a.join("x")).unwrap(), b"in", "{mode:?}");
            assert!(!a.join("nowhere").exists(), "{mode:?}: a dangling link is never followed");
            assert!(!a.join("m2").exists(), "{mode:?}");
        },
    );
}

/// A name made for a `DirHandle` call, as `d.infoAt(base + i.text())`, is
/// released after it (lower_frees.lsc, `readsKid`): 20,000 calls, each
/// with a fresh name of about 200 bytes, bump the heap by less than 500
/// KB after the first pass, where one kept name a call would take about
/// 4 MB.
#[test]
fn a_directory_handle_releases_the_names_it_reads() {
    let base = "n".repeat(200);
    let source = r#"fn main[fs, args, log, mem]():
  o <= fs.openDir(rootOf())
  if o is IoError:
    print("openDir: " + o.message)
    return
  let found = 0
  let start = 0
  let i = 0
  while i < 20000:
    if i == 1: now start = mem.taken()
    r <= o.infoAt("BASE" + i.text())
    if r is FileInfo: now found = found.add(1, saturate)
    made <= o.open("BASE" + i.text(), write: true, create: true, exclusive: true)
    if made is FileHandle: _ <= now made.close()
    now i = i + 1
  print(found)
  print(mem.taken() - start < 500_000)
  _ <= now o.close()
"#
    .replace("BASE", &base);
    same(
        "dir-names-released",
        &source,
        &[Mode::Native],
        0o022,
        |_| {},
        |_| "0\ntrue\n".to_string(),
        |_, _| {},
    );
}

/// A directory handle holds its directory: after the path is renamed and
/// a link to another directory takes its name, the handle still opens
/// the names of the directory it opened.
#[test]
fn a_directory_handle_holds_its_directory() {
    let source = format!(
        "{INFO_HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  opened_a <= fs.openDir(d + "/a")
  if opened_a is IoError:
    print("openDir: " + opened_a.message)
    return
  a = opened_a
  _ <= fs.rename(d + "/a", d + "/moved")
  _ <= fs.symlink(d + "/elsewhere", d + "/a")
  x <= a.open("x")
  if x is FileHandle:
    page <= x.readAt(0, 64)
    if page is Bytes: print("reads the held directory's x: " + page.hex())
    _ <= now x.close()
  held <= a.info()
  moved <= fs.info(d + "/moved")
  if held is FileInfo and moved is FileInfo: print("info is the moved directory: " + sameFile(held, moved).text())
  now_at <= a.infoAt("x")
  print("infoAt: " + shownInfo(now_at))
  _ <= now a.close()
"#
    );
    same(
        "dir-held",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("a")).unwrap();
            std::fs::write(root.join("a/x"), "in").unwrap();
            std::fs::set_permissions(root.join("a/x"), std::fs::Permissions::from_mode(0o644)).unwrap();
            std::fs::create_dir(root.join("elsewhere")).unwrap();
            std::fs::write(root.join("elsewhere/x"), "else, longer").unwrap();
        },
        |_| {
            "reads the held directory's x: 696e\ninfo is the moved directory: true\n\
infoAt: file 420 size 2 links 1\n"
                .to_string()
        },
        |_, _| {},
    );
}

/// `d.makeDir` makes its name in the directory the handle holds, never
/// at a path: after the held directory is renamed and a new directory
/// takes its old name, the directory made is in the renamed one. A name
/// already there is `already exists`, and a name that is not one name
/// ("", ".", "..", "/", one with a "/") is refused before any mkdirat,
/// as `d.open`'s are.
#[test]
fn a_directory_handle_makes_its_directory_where_it_is_held() {
    let source = format!(
        "{INFO_HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  opened_a <= fs.openDir(d + "/a", write: true)
  if opened_a is IoError:
    print("openDir: " + opened_a.message)
    return
  a = opened_a
  _ <= fs.rename(d + "/a", d + "/moved")
  _ <= fs.makeDir(d + "/a", mode: 0o755)
  md <= a.makeDir("new", mode: 0o750)
  print("makeDir after the rename: " + openedDir(md))
  if md is DirHandle:
    mi <= md.info()
    there <= fs.info(d + "/moved/new")
    if mi is FileInfo and there is FileInfo: print("made in the moved directory: " + sameFile(mi, there).text())
    _ <= now md.close()
  at_old <= fs.info(d + "/a/new")
  print("nothing at the old path: " + (at_old is IoError).text())
  again <= a.makeDir("new", mode: 0o750)
  print("makeDir again: " + openedDir(again))
  if again is IoError: print("  kind: " + kindOf(again))
  for name in ["", ".", "..", "/", d + "/abs", "x/", "new/inner", "sub/../x"]:
    r <= a.makeDir(name, mode: 0o700)
    label = if name == d + "/abs": "<root>/abs" else: name
    print("makeDir " + label + ": " + openedDir(r))
    if r is IoError: print("  kind: " + kindOf(r))
    if r is DirHandle: _ <= now r.close()
  _ <= now a.close()
"#
    );
    same(
        "dir-make-held",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("a")).unwrap();
        },
        |_| {
            "makeDir after the rename: ok\nmade in the moved directory: true\n\
nothing at the old path: true\nmakeDir again: already exists\n  kind: exists\n\
makeDir : not a single name\n  kind: invalid\nmakeDir .: not a single name\n  kind: invalid\n\
makeDir ..: not a single name\n  kind: invalid\nmakeDir /: not a single name\n  kind: invalid\n\
makeDir <root>/abs: not a single name\n  kind: invalid\nmakeDir x/: not a single name\n  kind: invalid\n\
makeDir new/inner: not a single name\n  kind: invalid\nmakeDir sub/../x: not a single name\n  kind: invalid\n"
                .to_string()
        },
        |root, _| {
            let made = std::fs::symlink_metadata(root.join("moved/new")).unwrap();
            assert!(made.is_dir(), "moved/new is not a directory");
            assert_eq!(made.permissions().mode() & 0o7777, 0o750);
            assert!(!root.join("a/new").exists(), "a/new was made at the old path");
            assert!(!root.join("abs").exists(), "an absolute name was made");
            let names: Vec<_> =
                std::fs::read_dir(root.join("moved")).unwrap().map(|e| e.unwrap().file_name()).collect();
            assert_eq!(names, vec![std::ffi::OsString::from("new")], "a refused name made something");
            assert_eq!(std::fs::read_dir(root.join("moved/new")).unwrap().count(), 0, "new/inner was made");
        },
    );
}

/// `fs.openDir` checks the path under each narrowing once, walking it as
/// `fs.open` does, and never follows a link at the last name; names
/// relative to the handle cannot leave it.
#[test]
fn open_dir_checks_the_path_under_each_narrowing() {
    let source = format!(
        "{DIR_HELPERS}{}",
        r#"fn openIn[fs.read, log](label: str, path: str):
  r <= fs.openDir(path)
  print(label + ": " + openedDir(r))
  if r is DirHandle:
    f <= r.open("f")
    print(label + " opens f: " + opened(f))
    if f is FileHandle: _ <= now f.close()
    up <= r.openDir("..")
    print(label + " opens ..: " + openedDir(up))
    _ <= now r.close()

fn openW[fs.read, fs.write, log](label: str, path: str):
  r <= fs.openDir(path, write: true)
  print(label + ": " + openedDir(r))
  if r is DirHandle: _ <= now r.close()

fn main[fs, args, log]():
  d = rootOf()
  jail = d + "/jail"
  <= openIn[fs.under(jail), log]("inside", jail + "/sub")
  <= openIn[fs.under(jail), log]("the narrowing's root", jail)
  <= openIn[fs.under(jail), log]("outside", d + "/secret")
  <= openIn[fs.under(jail), log]("dot-dot out", jail + "/../secret")
  <= openIn[fs.under(jail), log]("a link out", jail + "/out")
  <= openIn[fs.under(jail), log]("a link in", jail + "/insub")
  <= openIn[fs.under(jail), log]("through a link out", jail + "/out/inner")
  <= openIn[fs.under(jail), log]("missing inside", jail + "/missing")
  <= openIn("a link, not narrowed", jail + "/insub")
  <= openW[fs.read.under(d), fs.write.under(jail), log]("write outside fs.write's narrowing", d + "/secret")
  <= openW[fs.under(jail), log]("write inside", jail + "/sub")
"#
    );
    same(
        "dir-narrowed",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let jail = root.join("jail");
            std::fs::create_dir_all(jail.join("sub")).unwrap();
            std::fs::write(jail.join("sub/f"), "in").unwrap();
            std::fs::create_dir_all(root.join("secret/inner")).unwrap();
            std::fs::write(root.join("secret/f"), "secret").unwrap();
            std::os::unix::fs::symlink("../secret", jail.join("out")).unwrap();
            std::os::unix::fs::symlink("sub", jail.join("insub")).unwrap();
        },
        |_| {
            "inside: ok\ninside opens f: ok\ninside opens ..: not a single name\n\
the narrowing's root: ok\nthe narrowing's root opens f: not found\n\
the narrowing's root opens ..: not a single name\n\
outside: permission denied\ndot-dot out: permission denied\na link out: not a directory\n\
a link in: not a directory\nthrough a link out: permission denied\nmissing inside: not found\n\
a link, not narrowed: not a directory\n\
write outside fs.write's narrowing: permission denied\nwrite inside: ok\n"
                .to_string()
        },
        |_, _| {},
    );
}

/// The checker's rules for the new calls: `write:`, `create:` and
/// `exclusive:` written out; `create` needs `write`, `exclusive` needs
/// `create`, and `mode:`, `owner:` and `group:` need `exclusive: true`,
/// since only O_CREAT|O_EXCL proves this call made the file. On the node
/// target `fs.openDir` is refused, while `f.info()` and a waited close
/// build.
#[test]
fn the_checker_holds_the_directory_handle_rules() {
    let dir = fresh("dir-rules");
    for (name, call, said) in [
        (
            "mode-without-exclusive",
            "f <= d.open(\"x\", write: true, create: true, exclusive: false, mode: 0o600)",
            "`mode:` needs `exclusive: true`",
        ),
        (
            "owner-without-exclusive",
            "f <= d.open(\"x\", write: true, create: true, exclusive: false, mode: 0o600, owner: 0)",
            "`owner:` needs `exclusive: true`",
        ),
        (
            "owner-leave-as-is",
            "f <= d.open(\"x\", write: true, create: true, exclusive: true, mode: 0o600, owner: 4294967295)",
            "cannot prove that the value fits in `int in 0..4294967294`",
        ),
        (
            "exclusive-without-create",
            "f <= d.open(\"x\", write: true, create: false, exclusive: true)",
            "`exclusive: true` needs `create: true`",
        ),
        (
            "create-without-write",
            "f <= d.open(\"x\", write: false, create: true)",
            "`create: true` needs `write: true`",
        ),
        ("labels-out-of-order", "f <= d.open(\"x\", create: true)", "unexpected argument label `create`"),
        (
            "exclusive-not-written-out",
            "e = true\n  f <= d.open(\"x\", write: true, create: true, exclusive: e)",
            "`exclusive:` must be `true` or `false`",
        ),
        ("close-without-now", "c <= d.close()", "`close` changes its receiver; write `now "),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!(
            "fn main[fs]():\n  o <= fs.openDir(\".\", write: true)\n  if o is IoError: return\n  d = o\n  {call}\n"
        );
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(text(&out.stderr).contains(said), "{name}: {}", text(&out.stderr));
    }
    let node_dir = dir.join("node-dir.lsc");
    std::fs::write(
        &node_dir,
        "fn main[fs]():\n  o <= fs.openDir(\".\")\n  if o is DirHandle: _ <= now o.close()\n",
    )
    .unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        node_dir.to_str().unwrap(),
        "-o",
        dir.join("node-dir.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "fs.openDir built for node");
    assert!(
        text(&out.stderr).contains("`fs.openDir` is native only: node has no openat call"),
        "{}",
        text(&out.stderr)
    );
    let node_file = dir.join("node-file.lsc");
    std::fs::write(
        &node_file,
        "fn main[fs]():\n  f <= fs.open(\"db\", write: true, create: true)\n  if f is IoError: return\n  i <= f.info()\n  if i is FileInfo: _ = i.links\n  closed <= now f.close()\n  _ = closed\n",
    )
    .unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        node_file.to_str().unwrap(),
        "-o",
        dir.join("node-file.mjs").to_str().unwrap(),
    ]);
    assert!(out.status.success(), "f.info and a waited close build for node: {}", text(&out.stderr));
}

/// An exclusive create's `mode:` reaches only a file this call made: a
/// racer that keeps putting its own file (mode 0640, with bytes) at the
/// name never sees its mode changed, by an exclusive create or by a plain
/// one, which takes no `mode:` and changes no mode.
#[test]
fn a_create_never_changes_a_raced_file() {
    if !native_files() {
        return;
    }
    let source = format!(
        "{HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  opened_w <= fs.openDir(d + "/race", write: true)
  if opened_w is IoError:
    print("openDir: " + opened_w.message)
    return
  w = opened_w
  let violations = 0
  let n = 0
  while n < 400:
    now n = n + 1
    let bad = false
    if n.bitAnd(1) == 0:
      r <= w.open("f", write: true, create: true, exclusive: true, mode: 0o600)
      if r is FileHandle:
        i <= r.info()
        b <= r.readAt(0, 16)
        if i is FileInfo and b is Bytes:
          if b.length() > 0 or i.mode != 0o600: now bad = true
        _ <= now r.close()
      if r is IoError and r.message != "already exists": now bad = true
    else:
      r <= w.open("f", write: true, create: true)
      if r is FileHandle:
        i <= r.info()
        b <= r.readAt(0, 16)
        if i is FileInfo and b is Bytes:
          if b.length() > 0 and i.mode != 0o640: now bad = true
        _ <= now r.close()
      if r is IoError: now bad = true
    if bad: now violations = violations.add(1, saturate)
  print("violations: " + violations.text())
"#
    );
    let binary = build_native("create-race", &source);
    let root = fresh("create-race");
    let race = root.join("race");
    std::fs::create_dir(&race).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let racer = {
        let stop = stop.clone();
        let name = race.join("f");
        std::thread::spawn(move || {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            while !stop.load(Ordering::SeqCst) {
                let _ = std::fs::remove_file(&name);
                if let Ok(mut f) =
                    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o640).open(&name)
                {
                    let _ = f.write_all(b"racer");
                }
            }
        })
    };
    let out = run(std::slice::from_ref(&binary), &root, 0o022);
    stop.store(true, Ordering::SeqCst);
    racer.join().unwrap();
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(text(&out.stdout), "violations: 0\n");
}

/// `d.makeDir` changes no mode at all: under a same-uid racer that keeps
/// replacing the name with its own directory (mode 0700) or a link, each
/// call gives a handle on a directory, `already exists`, or `the
/// directory was made, but its name no longer holds a directory`, and
/// every directory keeps the mode its maker gave it.
#[test]
fn make_dir_holds_what_the_name_holds() {
    if !native_files() {
        return;
    }
    let source = format!(
        "{HELPERS}{DIR_HELPERS}{}",
        r#"fn main[fs, args, log]():
  d = rootOf()
  opened_w <= fs.openDir(d + "/race", write: true)
  if opened_w is IoError:
    print("openDir: " + opened_w.message)
    return
  w = opened_w
  let violations = 0
  let n = 0
  while n < 400:
    now n = n + 1
    r <= w.makeDir("m", mode: 0o755)
    if r is DirHandle:
      i <= r.info()
      if i is FileInfo:
        if i.kind != "dir" or (i.mode != 0o755 and i.mode != 0o700): now violations = violations.add(1, saturate)
      _ <= now r.close()
      _ <= fs.removeDir(d + "/race/m")
    elif r is IoError:
      ok = r.message == "already exists" or r.message == "the directory was made, but its name no longer holds a directory"
      if not ok: now violations = violations.add(1, saturate)
  print("violations: " + violations.text())
"#
    );
    let binary = build_native("makedir-race", &source);
    let root = fresh("makedir-race");
    let race = root.join("race");
    std::fs::create_dir(&race).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let racer = {
        let stop = stop.clone();
        let name = race.join("m");
        std::thread::spawn(move || {
            use std::os::unix::fs::DirBuilderExt;
            let mut turn = 0u32;
            while !stop.load(Ordering::SeqCst) {
                turn = turn.wrapping_add(1);
                let _ = std::fs::remove_dir(&name);
                let _ = std::fs::remove_file(&name);
                if turn.is_multiple_of(2) {
                    let _ = std::fs::DirBuilder::new().mode(0o700).create(&name);
                } else {
                    let _ = std::os::unix::fs::symlink("elsewhere", &name);
                }
            }
        })
    };
    let out = run(std::slice::from_ref(&binary), &root, 0o022);
    stop.store(true, Ordering::SeqCst);
    racer.join().unwrap();
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(text(&out.stdout), "violations: 0\n");
}

/// Takes a write lease (fcntl `F_SETLEASE`, `F_WRLCK`, as nfsd and Samba
/// take) on `path`, a file this test made and holds no other descriptor
/// of, with the lease-break signal set to SIGURG, which is ignored by
/// default, so the break a program's open starts never ends the test.
/// The lease remains until the file is dropped or the kernel forcibly
/// breaks it after the lease-break timeout. `None` where the file
/// system takes no lease (EINVAL).
#[cfg(target_os = "linux")]
fn leased(path: &Path) -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_SETLEASE: i32 = 1024;
    const F_SETSIG: i32 = 10;
    const F_WRLCK: i32 = 1;
    const SIGURG: i32 = 23;
    let file = std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap();
    let fd = file.as_raw_fd();
    // SAFETY: fcntl on a descriptor this test holds open, with int arguments.
    let signal = unsafe { fcntl(fd, F_SETSIG, SIGURG) };
    assert_eq!(signal, 0, "F_SETSIG: {}", std::io::Error::last_os_error());
    // SAFETY: as above.
    if unsafe { fcntl(fd, F_SETLEASE, F_WRLCK) } != 0 {
        let error = std::io::Error::last_os_error();
        assert_eq!(error.raw_os_error(), Some(22), "F_SETLEASE: {error}");
        return None;
    }
    Some(file)
}

/// The lease `holder` (from `leased`) holds now, by fcntl `F_GETLEASE`:
/// `F_WRLCK` (1) while no one has started its break, and while a break
/// runs the lease it is to become: `F_RDLCK` (0) after another process's
/// open to read, `F_UNLCK` (2) after an open to write.
#[cfg(target_os = "linux")]
fn lease_state(holder: &std::fs::File) -> i32 {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_GETLEASE: i32 = 1025;
    // SAFETY: fcntl on a descriptor this test holds open.
    let state = unsafe { fcntl(holder.as_raw_fd(), F_GETLEASE) };
    assert!(state >= 0, "F_GETLEASE: {}", std::io::Error::last_os_error());
    state
}

/// Linux: a regular file under another process's lease that
/// conflicts with the access is EWOULDBLOCK to an open with O_NONBLOCK
/// (open(2)), and every `fs.open`, `d.open` and `fs.copyFile` open is one
/// (docs/file-handle.md, "Opening", item 4.3). So the open fails at once,
/// with its own message, an `OtherIoError` that still begins `I/O
/// failed`, rather than a bare `I/O failed` or a wait for the holder:
/// `fs.open`, to read and to write, with no narrowing and under `fs.under`,
/// and `fs.copyFile` from and onto the leased file (native and node);
/// `d.open` (native: node has no `DirHandle`); and node's
/// `fs.readTextStrict`, and `fs.writeText` and `fs.writeBytes` called
/// without `createNew:` or `mode:`, under `fs.under`, whose open is
/// O_NONBLOCK there alone (native's, and node's without a narrowing or
/// with options, wait, so they are not run here). Once the lease is gone, the same programs open,
/// read, write and copy the same file.
#[cfg(target_os = "linux")]
#[test]
fn a_leased_file_fails_to_open_at_once_with_its_own_error() {
    let common = "fn named(r: FileHandle | IoError) -> str:
  if r:
    | is OtherIoError: \"other \" + r.message
    | is IoError: r.message
    | else: \"ok\"

fn tryOpen[fs.read, fs.write, log](label: str, path: str):
  r <= fs.open(path)
  print(label + \": \" + named(r))
  if r is FileHandle:
    now r.close()
  w <= fs.open(path, write: true)
  print(label + \" to write: \" + named(w))
  if w is FileHandle:
    now w.close()

";
    let both = format!(
        "{common}fn main[fs, args, log]():
  d = rootOf()
  <= tryOpen(\"open\", d + \"/f\")
  <= tryOpen[fs.under(d), log](\"open, narrowed\", d + \"/f\")
  from <= fs.copyFile(d + \"/f\", d + \"/g\")
  if from:
    | is OtherIoError: print(\"copy from: other \" + from.message)
    | is IoError: print(\"copy from: \" + from.message)
    | else: print(\"copy from: ok\")
  onto <= fs.copyFile(d + \"/src\", d + \"/f\", overwrite: true)
  if onto:
    | is OtherIoError: print(\"copy onto: other \" + onto.message)
    | is IoError: print(\"copy onto: \" + onto.message)
    | else: print(\"copy onto: ok\")
"
    );
    let held = format!(
        "{common}fn main[fs, args, log]():
  d = rootOf()
  h <= fs.openDir(d, write: true)
  if h is DirHandle:
    r <= h.open(\"f\")
    print(\"held open: \" + named(r))
    if r is FileHandle:
      now r.close()
    w <= h.open(\"f\", write: true)
    print(\"held open to write: \" + named(w))
    if w is FileHandle:
      now w.close()
    now h.close()
"
    );
    let text_calls = "fn readIn[fs.read, log](path: str):
  t <= fs.readTextStrict(path)
  if t:
    | is OtherIoError: print(\"readTextStrict, narrowed: other \" + t.message)
    | is IoError: print(\"readTextStrict, narrowed: \" + t.message)
    | else: print(\"readTextStrict, narrowed: \" + t)

fn writeIn[fs.write, log](path: str):
  r <= fs.writeText(path, \"again\")
  if r:
    | is OtherIoError: print(\"writeText, narrowed: other \" + r.message)
    | is IoError: print(\"writeText, narrowed: \" + r.message)
    | else: print(\"writeText, narrowed: ok\")
  b <= fs.writeBytes(path, \"bytes\".bytes())
  if b:
    | is OtherIoError: print(\"writeBytes, narrowed: other \" + b.message)
    | is IoError: print(\"writeBytes, narrowed: \" + b.message)
    | else: print(\"writeBytes, narrowed: ok\")

fn main[fs, args, log]():
  d = rootOf()
  <= readIn[fs.under(d), log](d + \"/f\")
  <= writeIn[fs.under(d), log](d + \"/f\")
";
    let lease = "other I/O failed: another process holds a lease (EWOULDBLOCK)";
    let file_lease = "other file I/O failed: another process holds a lease (EWOULDBLOCK)";
    let runs: [(&str, String, &[Mode], String, String); 3] = [
        (
            "lease-open",
            both,
            &MODES,
            format!(
                "open: {lease}\nopen to write: {lease}\nopen, narrowed: {lease}\nopen, narrowed to write: {lease}\n\
                 copy from: {lease}\ncopy onto: {lease}\n"
            ),
            "open: ok\nopen to write: ok\nopen, narrowed: ok\nopen, narrowed to write: ok\n\
             copy from: ok\ncopy onto: ok\n"
                .to_string(),
        ),
        (
            "lease-held-open",
            held,
            &[Mode::Native],
            format!("held open: {lease}\nheld open to write: {lease}\n"),
            "held open: ok\nheld open to write: ok\n".to_string(),
        ),
        (
            "lease-text",
            text_calls.to_string(),
            &[Mode::Plain, Mode::Poisoned, Mode::Permission],
            format!(
                "readTextStrict, narrowed: {file_lease}\nwriteText, narrowed: {file_lease}\n\
                 writeBytes, narrowed: {file_lease}\n"
            ),
            "readTextStrict, narrowed: in\nwriteText, narrowed: ok\nwriteBytes, narrowed: ok\n".to_string(),
        ),
    ];
    for (name, source, modes, leased_out, after) in runs {
        let source = format!("{HELPERS}{source}");
        let script =
            (node_available() && modes.iter().any(|&m| m != Mode::Native)).then(|| build(name, &source));
        let binary = modes.contains(&Mode::Native).then(|| build_native(name, &source));
        for &mode in modes {
            let program = if mode == Mode::Native { &binary } else { &script };
            let Some(program) = program else {
                eprintln!("{name}: {mode:?} skipped: node is not installed");
                continue;
            };
            let root = fresh(&format!("{name}-{mode:?}"));
            std::fs::write(root.join("f"), "in").unwrap();
            std::fs::write(root.join("src"), "src").unwrap();
            // Mode 0644 whatever this process's umask: node's permission
            // model refuses a copy whose new file, made under the run's
            // umask 022, cannot get its source's mode bits (`$fsCopyPrepare`).
            for name in ["f", "src"] {
                std::fs::set_permissions(root.join(name), std::fs::Permissions::from_mode(0o644)).unwrap();
            }
            let Some(holder) = leased(&root.join("f")) else {
                eprintln!("skipped: this file system takes no lease");
                return;
            };
            let started = std::time::Instant::now();
            let out = run(&command(program, mode, &root), &root, 0o022);
            assert_eq!(
                text(&out.stdout),
                leased_out,
                "{name} {mode:?}, leased (stderr: {})",
                text(&out.stderr)
            );
            assert_eq!(text(&out.stderr), "", "{name} {mode:?}, leased: standard error");
            assert_eq!(
                out.status.code(),
                Some(0),
                "{name} {mode:?}, leased: exit status (signal {:?})",
                out.status.signal()
            );
            // The kernel's lease break time is 45 seconds by default: an open
            // that waited for it would take that long.
            assert!(started.elapsed() < Duration::from_secs(20), "{name} {mode:?}: the opens waited");
            // Read through the holder's own descriptor: a new open of the
            // file would itself break the lease and wait for the timeout.
            let mut kept = [0u8; 8];
            let got = std::os::unix::fs::FileExt::read_at(&holder, &mut kept, 0).unwrap();
            assert_eq!(&kept[..got], b"in", "{name} {mode:?}: unchanged");
            assert!(!root.join("g").exists(), "{name} {mode:?}: no copy made");
            drop(holder);
            let out = run(&command(program, mode, &root), &root, 0o022);
            assert_eq!(
                text(&out.stdout),
                after,
                "{name} {mode:?}, after the lease (stderr: {})",
                text(&out.stderr)
            );
            assert_eq!(text(&out.stderr), "", "{name} {mode:?}, after the lease: standard error");
            assert_eq!(
                out.status.code(),
                Some(0),
                "{name} {mode:?}, after the lease: exit status (signal {:?})",
                out.status.signal()
            );
        }
    }
}

/// Linux: the calls that open a file only on the way to their real
/// work go on past another process's lease, as native's do. `fs.chmod` and
/// `fs.rename(noReplace: true)`, with no narrowing and under `fs.under`,
/// natively and in every node mode, permission model included, both say
/// ok and do the work: the files end up renamed, with the new mode. On
/// node, chmod's and rename's O_NONBLOCK opens take EAGAIN as a found file,
/// which then passes the real-path check (`$fsOpenFoundFile`); that open
/// still starts the holder's lease break, which native's chmod and
/// rename, opening nothing, do not (each holder's `lease_state` after the
/// run pins both). `fs.diskSpace` does the same, natively and on plain
/// and poisoned node: node's narrowed call opens with O_PATH, which breaks
/// no lease, as native's does, and every holder's lease is unbroken after
/// it. Under node's permission model the harness's grants leave out
/// /proc/self/fd, so there a narrowed `fs.diskSpace` fails closed with
/// `I/O failed`, as before the Linux open-by-path change; with a read grant on /proc added
/// (`lease-disk-space-permission-proc`) it succeeds. `fs.tryLock` and
/// `fs.lock` (native only) open their lock file to read and write. Where
/// another process holds a lease on that file, each fails at once with
/// the lease's error, as `fs.open` does.
#[cfg(target_os = "linux")]
#[test]
fn calls_that_only_open_on_the_way_go_on_past_a_lease() {
    let said = "fn said(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

";
    let change = format!(
        "{said}fn chmodIn[fs.write, log](label: str, path: str):
  r <= fs.chmod(path, mode: 0o600)
  print(label + \": \" + said(r))

fn renameIn[fs.write, log](label: str, from: str, to: str):
  r <= fs.rename(from, to, noReplace: true)
  print(label + \": \" + said(r))

fn main[fs, args, log]():
  d = rootOf()
  <= chmodIn(\"chmod\", d + \"/f\")
  <= chmodIn[fs.under(d), log](\"chmod, narrowed\", d + \"/g\")
  <= renameIn(\"rename\", d + \"/f\", d + \"/f2\")
  <= renameIn[fs.under(d), log](\"rename, narrowed\", d + \"/g\", d + \"/g2\")
"
    );
    let space = "fn space(r: DiskSpace | IoError) -> str:
  if r:
    | is SandboxError: \"sandbox \" + r.message
    | is IoError: r.message
    | else: \"ok\"

fn spaceIn[fs.read, log](label: str, path: str):
  r <= fs.diskSpace(path)
  print(label + \": \" + space(r))

fn main[fs, args, log]():
  d = rootOf()
  <= spaceIn(\"diskSpace\", d + \"/f\")
  <= spaceIn[fs.under(d), log](\"diskSpace, narrowed\", d + \"/g\")
";
    let lock = "fn main[fs, args, log]():
  d = rootOf()
  l <= fs.tryLock(d + \"/f\")
  if l:
    | is IoError: print(\"tryLock: \" + l.message)
    | is FileLock:
      print(\"tryLock: ok\")
      now l.close()
    | else: print(\"tryLock: held\")
  w <= fs.lock(d + \"/f\", timeout_ms: 30000)
  if w:
    | is IoError: print(\"lock: \" + w.message)
    | is FileLock:
      print(\"lock: ok\")
      now w.close()
";
    let lease = "I/O failed: another process holds a lease (EWOULDBLOCK)";
    // Each run: its name, source, modes, expected output, the files it
    // leases, and whether it renames them (f to f2 and g to g2, mode 0600).
    type LeaseRun<'a> = (&'a str, String, &'a [Mode], String, &'a [&'a str], bool);
    let runs: [LeaseRun; 5] = [
        (
            "lease-chmod-rename",
            format!("{HELPERS}{change}"),
            &MODES,
            "chmod: ok\nchmod, narrowed: ok\nrename: ok\nrename, narrowed: ok\n".to_string(),
            &["f", "g"],
            true,
        ),
        (
            "lease-disk-space",
            format!("{HELPERS}{space}"),
            &[Mode::Plain, Mode::Poisoned, Mode::Native],
            "diskSpace: ok\ndiskSpace, narrowed: ok\n".to_string(),
            &["f", "g"],
            false,
        ),
        // Under node's permission model the narrowed call's realpath of
        // /proc/self/fd/<fd> is refused, as the run's grants leave /proc
        // out: it fails closed, `I/O failed`, as before that change, and not a
        // `SandboxError`, since no narrowing refused it.
        (
            "lease-disk-space-permission",
            format!("{HELPERS}{space}"),
            &[Mode::Permission],
            "diskSpace: ok\ndiskSpace, narrowed: I/O failed\n".to_string(),
            &["f", "g"],
            false,
        ),
        // With a read grant covering /proc/self/fd (here all of /proc, as
        // /proc/self is a link), the narrowed call succeeds under the
        // permission model too.
        (
            "lease-disk-space-permission-proc",
            format!("{HELPERS}{space}"),
            &[Mode::Permission],
            "diskSpace: ok\ndiskSpace, narrowed: ok\n".to_string(),
            &["f", "g"],
            false,
        ),
        (
            "lease-lock-file",
            format!("{HELPERS}{lock}"),
            &[Mode::Native],
            format!("tryLock: {lease}\nlock: {lease}\n"),
            &["f"],
            false,
        ),
    ];
    for (name, source, modes, expected, leased_names, renames) in runs {
        let script =
            (node_available() && modes.iter().any(|&m| m != Mode::Native)).then(|| build(name, &source));
        let binary = modes.contains(&Mode::Native).then(|| build_native(name, &source));
        for &mode in modes {
            let program = if mode == Mode::Native { &binary } else { &script };
            let Some(program) = program else {
                eprintln!("{name}: {mode:?} skipped: node is not installed");
                continue;
            };
            let root = fresh(&format!("{name}-{mode:?}"));
            let mut holders = Vec::new();
            for leased_name in leased_names {
                std::fs::write(root.join(leased_name), "in").unwrap();
                std::fs::set_permissions(root.join(leased_name), std::fs::Permissions::from_mode(0o644))
                    .unwrap();
                let Some(holder) = leased(&root.join(leased_name)) else {
                    eprintln!("skipped: this file system takes no lease");
                    return;
                };
                holders.push(holder);
            }
            let started = std::time::Instant::now();
            let mut argv = command(program, mode, &root);
            if name == "lease-disk-space-permission-proc" {
                argv.insert(argv.len() - 1, "--allow-fs-read=/proc".into());
            }
            let out = run(&argv, &root, 0o022);
            assert_eq!(text(&out.stdout), expected, "{name} {mode:?} (stderr: {})", text(&out.stderr));
            assert_eq!(text(&out.stderr), "", "{name} {mode:?}: standard error");
            assert_eq!(
                out.status.code(),
                Some(0),
                "{name} {mode:?}: exit status (signal {:?})",
                out.status.signal()
            );
            // The kernel's lease break time is 45 seconds by default: a call
            // that waited for it would take that long.
            assert!(started.elapsed() < Duration::from_secs(20), "{name} {mode:?}: a call waited");
            // Whose break each run starts: none for diskSpace, and none
            // for native chmod and rename, which open nothing; node's
            // chmod and rename open to read first (F_RDLCK), and tryLock
            // opens its lock file to write (F_UNLCK).
            let want = match name {
                "lease-chmod-rename" if mode != Mode::Native => 0,
                "lease-lock-file" => 2,
                _ => 1,
            };
            for (holder, leased_name) in holders.iter().zip(leased_names.iter()) {
                assert_eq!(lease_state(holder), want, "{name} {mode:?}: {leased_name}'s lease");
            }
            if renames {
                for (from, to) in [("f", "f2"), ("g", "g2")] {
                    assert!(!root.join(from).exists(), "{name} {mode:?}: {from} is still there");
                    assert_eq!(mode_bits(&root.join(to)), 0o600, "{name} {mode:?}: {to}'s mode");
                }
            }
            drop(holders);
        }
    }
}

/// A `FileHandle`'s `flock`, `unflock`, `info` and `setModifiedNs` are new since lsc-89a37e35,
/// whose `FileHandle` had only its built-in-first methods: beside the root
/// module's own function of the name that takes a `FileHandle`, a call of one
/// is an error that names both and says no tool rewrites it, never a silent
/// switch from the program's function to the built-in.
/// `size`, which that release had and every pin called first, keeps its call.
#[test]
fn an_own_flock_beside_the_handle_s_is_an_error_naming_both() {
    let source = |name: &str, wait: &str| {
        format!(
            "fn {name}(f: FileHandle) -> int:\n  1\n\nfn main[fs]() -> null | IoError:\n  opened <= fs.open(\"/tmp/x\")\n  if opened is FileHandle:\n    n {wait} opened.{name}()\n    _ = n\n  null\n"
        )
    };
    for name in ["flock", "unflock", "info", "setModifiedNs"] {
        let dir = fresh("own-new-method");
        let src = dir.join("own.lsc");
        std::fs::write(&src, source(name, "<=")).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success(), "{name}: {said}");
        assert!(
            said.contains(&format!("`FileHandle`'s built-in method `{name}`, not your function `{name}`")),
            "{said}"
        );
        assert!(said.contains("`lsc migrate` does not rewrite it"), "{said}");
    }
    let dir = fresh("own-old-method");
    let src = dir.join("own.lsc");
    std::fs::write(&src, source("size", "<=")).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "size: {said}");
    assert!(!said.contains("not your function"), "{said}");
}

// --- `f.setModifiedNs(ns)` and `setTimes: true` (docs/file-handle.md, "Times") ---

/// A file's modified time in signed nanoseconds since the epoch, from its
/// `struct stat`, as `FileInfo.modifiedNs` gives it.
fn modified_ns(path: &Path) -> i128 {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).unwrap();
    i128::from(m.mtime()) * 1_000_000_000 + i128::from(m.mtime_nsec())
}

fn accessed_ns(path: &Path) -> i128 {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).unwrap();
    i128::from(m.atime()) * 1_000_000_000 + i128::from(m.atime_nsec())
}

fn inode(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).unwrap().ino()
}

/// Sets `path`'s access and modified times, each whole seconds and
/// nanoseconds after the epoch, through the file itself.
fn set_times(path: &Path, accessed: (u64, u32), modified: (u64, u32)) {
    let at = |(s, n): (u64, u32)| std::time::UNIX_EPOCH + Duration::new(s, n);
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_times(std::fs::FileTimes::new().set_accessed(at(accessed)).set_modified(at(modified))).unwrap();
}

fn running_as_root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0")
}

/// The message a time the file system can't hold gives (runtime/files.lsc,
/// `modifiedNotKept`).
const NOT_KEPT: &str = "OtherIoError the file system keeps another modified time";

const TIMES_HELPERS: &str = "fn setShown[log](label: str, f: FileHandle, ns: int):
  r <= f.setModifiedNs(ns)
  if r is IoError:
    print(label + \": \" + said(r))
    return
  i <= f.info()
  if i is IoError:
    print(label + \": info \" + said(i))
    return
  print(label + \": \" + i.modifiedNs.text())

";

/// Builds `source` natively, after `HELPERS`, `NAME_HELPERS` and
/// `TIMES_HELPERS`, and runs it on `root`; its standard error must be
/// empty and its exit 0. None where the native file handle does not build.
fn run_times(name: &str, source: &str, root: &Path) -> Option<String> {
    if !native_files() {
        eprintln!("{name}: skipped: the native file handle does not build on this target");
        return None;
    }
    let binary = build_native(name, &format!("{HELPERS}{NAME_HELPERS}{TIMES_HELPERS}{source}"));
    let out = run(&[binary], root, 0o022);
    assert_eq!(text(&out.stderr), "", "{name}: standard error");
    assert_eq!(out.status.code(), Some(0), "{name}: exit status (signal {:?})", out.status.signal());
    Some(text(&out.stdout))
}

/// `f.setModifiedNs(ns)` sets the held file's modified time to `ns`, any
/// int: floor division gives the seconds and 0..999999999 nanoseconds, so
/// -1 is second -1 and 999999999 ns, and the least int has no overflow.
/// Each time round-trips through `f.info()` to the nanosecond, past
/// fs.setModifiedMs's 0..8589934591999 ms too; the last one also through
/// `fs.info()` and the file's own stat, after `f.sync()`, and the access
/// time stays as it was. Where the file system can't hold a time
/// (Linux clamps to its range: ext4 holds 1901 to 2446), the call is an
/// error, never a time other than the one asked for. tmpfs holds every
/// int, so on Linux the whole range runs there exactly; APFS was seen to
/// hold every int too (an Apple Silicon Mac, Dec 6, 2026), so on macOS a test folder
/// on APFS runs the whole range exactly. Any other file system (the build
/// directory's ext4 or xfs) runs times in 1901..2038 exactly, and the rest
/// is exact or the error. docs/file-handle.md, "Times", item 1.6, records
/// what each was seen to keep.
#[test]
fn set_modified_ns_sets_the_held_file_s_time_exactly() {
    let source = "fn main[fs, args, log]():
  d = rootOf()
  f <= fs.open(d + \"/a\", write: true)
  if f is IoError:
    print(\"open: \" + f.message)
    return
  <= setShown(\"sub-ms\", f, 1700000000123456789)
  <= setShown(\"one ns\", f, 1)
  <= setShown(\"epoch\", f, 0)
  <= setShown(\"minus one ns\", f, -1)
  <= setShown(\"minus a second and a ns\", f, -1000000001)
  <= setShown(\"1960\", f, -315619199999999999)
  <= setShown(\"past setModifiedMs\", f, 8589934592000000001)
  <= setShown(\"2250\", f, 8836128000123456789)
  <= setShown(\"largest\", f, int.max)
  <= setShown(\"least\", f, int.min)
  <= setShown(\"again\", f, 1700000000123456789)
  s <= f.sync()
  print(\"sync: \" + said(s))
  p <= fs.info(d + \"/a\")
  if p is FileInfo: print(\"fs.info: \" + p.modifiedNs.text())
  now f.close()
  c <= f.setModifiedNs(5)
  print(\"after close: \" + said(c))
";
    let exact: [(&str, i128, bool); 11] = [
        ("sub-ms", 1_700_000_000_123_456_789, true),
        ("one ns", 1, true),
        ("epoch", 0, true),
        ("minus one ns", -1, true),
        ("minus a second and a ns", -1_000_000_001, true),
        ("1960", -315_619_199_999_999_999, true),
        ("past setModifiedMs", 8_589_934_592_000_000_001, false),
        ("2250", 8_836_128_000_123_456_789, false),
        ("largest", i128::from(i64::MAX), false),
        ("least", i128::from(i64::MIN), false),
        ("again", 1_700_000_000_123_456_789, true),
    ];
    let mut roots = vec![(fresh("set-modified"), false)];
    // tmpfs, which holds every int's time exactly, where there is one.
    let shm = Path::new("/dev/shm");
    let mut made_shm = None;
    if cfg!(target_os = "linux") && shm.is_dir() {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = shm.join(format!(
            "lsc-file-handle-set-modified-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        if std::fs::create_dir(&dir).is_ok() {
            made_shm = Some(dir.clone());
            roots.push((dir, true));
        }
    }
    for (root, whole_range) in &roots {
        let a = root.join("a");
        std::fs::write(&a, "kept").unwrap();
        set_times(&a, (1_000_000_000, 5), (1_100_000_000, 0));
        let Some(out) = run_times("set-modified", source, root) else { return };
        // What this file system kept, for the record (docs/file-handle.md,
        // "Times", item 1.6, lists what each was seen to keep).
        let kind = if cfg!(target_os = "linux") {
            let o = Command::new("stat").args(["-f", "-c", "%T"]).arg(root).output();
            o.map(|o| text(&o.stdout).trim().to_string()).unwrap_or_default()
        } else {
            mac_file_system(root)
        };
        let whole_range = *whole_range || (cfg!(target_os = "macos") && kind == "apfs");
        eprintln!(
            "set-modified: {} (file system {kind:?}, whole range {whole_range}):\n{out}",
            root.display()
        );
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), exact.len() + 3, "{}: {out}", root.display());
        for (i, (label, ns, strict)) in exact.iter().enumerate() {
            let line = lines[i];
            let want = format!("{label}: {ns}");
            if *strict || whole_range {
                assert_eq!(line, want, "{}: {out}", root.display());
            } else {
                assert!(
                    line == want || line == format!("{label}: {NOT_KEPT}"),
                    "{}: {line}\n{out}",
                    root.display()
                );
                if line != want {
                    eprintln!("set-modified: {}: the file system keeps no {label}", root.display());
                }
            }
        }
        let rest = &lines[exact.len()..];
        assert_eq!(
            rest,
            [
                "sync: ok",
                "fs.info: 1700000000123456789",
                "after close: ClosedError the file handle is closed"
            ],
            "{}: {out}",
            root.display()
        );
        assert_eq!(modified_ns(&a), 1_700_000_000_123_456_789, "{}", root.display());
        assert_eq!(accessed_ns(&a), 1_000_000_000_000_000_005, "{}: the access time", root.display());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "kept");
    }
    if let Some(dir) = made_shm {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// The type of the file system `root` is on, on macOS: the mount point
/// `df` names for it, then that mount's type in `mount`'s list ("apfs"),
/// or "" when either can't be read.
fn mac_file_system(root: &Path) -> String {
    let df = Command::new("df").arg(root).output().map(|o| text(&o.stdout)).unwrap_or_default();
    let Some(mount) = df.lines().nth(1).and_then(|l| l.split_whitespace().last()) else {
        return String::new();
    };
    let mounts = Command::new("/sbin/mount").output().map(|o| text(&o.stdout)).unwrap_or_default();
    let on = format!(" on {mount} (");
    mounts
        .lines()
        .find_map(|l| {
            l.split_once(&on).map(|(_, rest)| rest.split([',', ')']).next().unwrap_or("").trim().to_string())
        })
        .unwrap_or_default()
}

/// The time goes to the held file, never to whatever is at its path now:
/// after a rename and a new file at the name, after a rename and a symbolic
/// link at the name, and after an unlink and a new file, only the held
/// inode's time changes; the file now at the path, and a link's target,
/// keep theirs. A `setTimes: true` handle holds its file the same way.
#[test]
fn set_modified_ns_sets_the_held_inode_after_a_rename_or_replace() {
    let source = "fn main[fs, args, log]():
  d = rootOf()
  a <= fs.open(d + \"/a\", write: true)
  if a is FileHandle:
    m1 <= fs.rename(d + \"/a\", d + \"/a.old\")
    w1 <= fs.writeText(d + \"/a\", \"B\")
    print(\"rename a, write at a: \" + said(m1) + \" \" + said(w1))
    <= setShown(\"a, renamed and replaced\", a, 1234567890123456789)
    now a.close()
  c <= fs.open(d + \"/c\", setTimes: true)
  if c is FileHandle:
    m2 <= fs.rename(d + \"/c\", d + \"/c.old\")
    l2 <= fs.symlink(\"b2\", d + \"/c\")
    print(\"rename c, link at c: \" + said(m2) + \" \" + said(l2))
    <= setShown(\"c, renamed, a link at its name\", c, -1234567890123456789)
    now c.close()
  e <= fs.open(d + \"/e\", write: true)
  if e is FileHandle:
    r3 <= fs.remove(d + \"/e\")
    w3 <= fs.writeText(d + \"/e\", \"E2\")
    print(\"remove e, write at e: \" + said(r3) + \" \" + said(w3))
    <= setShown(\"e, removed and replaced\", e, 999999999)
    now e.close()
";
    let root = fresh("set-modified-held");
    for name in ["a", "c", "e", "b2"] {
        std::fs::write(root.join(name), name).unwrap();
        set_times(&root.join(name), (1_500_000_000, 0), (1_500_000_000, 0));
    }
    let (a_ino, c_ino) = (inode(&root.join("a")), inode(&root.join("c")));
    let Some(out) = run_times("set-modified-held", source, &root) else { return };
    assert_eq!(
        out,
        "rename a, write at a: ok ok\na, renamed and replaced: 1234567890123456789\n\
rename c, link at c: ok ok\nc, renamed, a link at its name: -1234567890123456789\n\
remove e, write at e: ok ok\ne, removed and replaced: 999999999\n"
    );
    assert_eq!(inode(&root.join("a.old")), a_ino);
    assert_eq!(modified_ns(&root.join("a.old")), 1_234_567_890_123_456_789);
    assert_eq!(std::fs::read_to_string(root.join("a")).unwrap(), "B");
    assert_ne!(modified_ns(&root.join("a")), 1_234_567_890_123_456_789);
    assert_eq!(inode(&root.join("c.old")), c_ino);
    assert_eq!(modified_ns(&root.join("c.old")), -1_234_567_890_123_456_789);
    assert!(std::fs::symlink_metadata(root.join("c")).unwrap().file_type().is_symlink());
    assert_ne!(modified_ns(&root.join("c")), -1_234_567_890_123_456_789);
    assert_eq!(modified_ns(&root.join("b2")), 1_500_000_000_000_000_000, "the link's target");
    assert_eq!(std::fs::read_to_string(root.join("e")).unwrap(), "E2");
    assert_ne!(modified_ns(&root.join("e")), 999_999_999);
}

/// `setTimes: true` opens an owned file read-only (O_RDONLY), where
/// `write: true` is `permission denied` on a file of mode 0o400, with
/// leave to set its modified time: futimens with a time asks for the
/// file's ownership, not a descriptor that writes. `writeAt` and
/// `truncate` stay refused as read-only, a plain read-only handle may not
/// set the time, and the time goes to the held file after a rename. On
/// `d.open` it needs a `DirHandle` opened with `write: true`, and on
/// `fs.open` `fs.write` too, checked at the open under each narrowing.
#[test]
fn set_times_opens_an_owned_read_only_file_to_set_its_time() {
    let source = "fn setUnder[fs.read, fs.write, log](label: str, path: str, ns: int):
  f <= fs.open(path, setTimes: true)
  if f is IoError:
    print(label + \": \" + f.message)
    return
  <= setShown(label, f, ns)
  now f.close()

fn main[fs, args, log]():
  d = rootOf()
  top = d + \"/top\"
  w <= fs.open(top + \"/ro\", write: true)
  print(\"fs.open, write: \" + opened(w))
  if w is FileHandle: now w.close()
  f <= fs.open(top + \"/ro\", setTimes: true)
  if f is IoError:
    print(\"fs.open, setTimes: \" + said(f))
    return
  print(\"fs.open, setTimes: ok\")
  <= setShown(\"sub-ms\", f, 1700000000123456789)
  <= setShown(\"negative\", f, -1000000001)
  <= setShown(\"minus one ns\", f, -1)
  x <= f.writeAt(0, \"x\".bytes())
  print(\"writeAt: \" + said(x))
  t <= f.truncate(0)
  print(\"truncate: \" + said(t))
  m <= fs.rename(top + \"/ro\", top + \"/ro.old\")
  b <= fs.writeText(top + \"/ro\", \"B\")
  print(\"rename, replace: \" + said(m) + \" \" + said(b))
  <= setShown(\"after the rename\", f, 1600000000000000001)
  now f.close()
  plain <= fs.open(top + \"/ro.old\")
  if plain is FileHandle:
    p <= plain.setModifiedNs(1)
    print(\"plain read-only handle: \" + said(p))
    now plain.close()
  dir <= fs.openDir(top, write: true)
  if dir is IoError:
    print(\"openDir: \" + said(dir))
    return
  dw <= dir.open(\"ro2\", write: true)
  print(\"d.open, write: \" + opened(dw))
  if dw is FileHandle: now dw.close()
  g <= dir.open(\"ro2\", write: false, setTimes: true)
  if g is IoError:
    print(\"d.open, setTimes: \" + said(g))
    return
  print(\"d.open, setTimes: ok\")
  <= setShown(\"by name\", g, -1)
  <= setShown(\"by name, sub-ms\", g, 1700000000000000999)
  gx <= g.writeAt(0, \"x\".bytes())
  print(\"d.open, writeAt: \" + said(gx))
  gt <= g.truncate(0)
  print(\"d.open, truncate: \" + said(gt))
  m2 <= dir.rename(\"ro2\", \"ro2.old\")
  print(\"d.rename: \" + said(m2))
  <= setShown(\"by name, renamed\", g, 1500000000000000007)
  now g.close()
  now dir.close()
  rdir <= fs.openDir(top, write: false)
  if rdir is DirHandle:
    rg <= rdir.open(\"ro.old\", write: false, setTimes: true)
    print(\"read-only directory, setTimes: \" + opened(rg))
    if rg is FileHandle: now rg.close()
    now rdir.close()
  <= setUnder[fs.read.under(d), fs.write.under(d + \"/jail\"), log](\"outside fs.write's narrowing\", top + \"/ro.old\", 7)
  <= setUnder[fs.under(top), log](\"inside both\", top + \"/ro.old\", 1700000000123456789)
";
    let root = fresh("set-times");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::fs::create_dir(root.join("jail")).unwrap();
    for (name, body) in [("ro", "keep"), ("ro2", "keep2")] {
        std::fs::write(top.join(name), body).unwrap();
        std::fs::set_permissions(top.join(name), std::fs::Permissions::from_mode(0o400)).unwrap();
    }
    let Some(out) = run_times("set-times", source, &root) else { return };
    // Root opens a file of mode 0o400 to write all the same.
    let denied = if running_as_root() { "ok" } else { "permission denied" };
    let read_only = "InvalidError the file handle is read-only";
    assert_eq!(
        out,
        format!(
            "fs.open, write: {denied}\nfs.open, setTimes: ok\nsub-ms: 1700000000123456789\n\
negative: -1000000001\nminus one ns: -1\nwriteAt: {read_only}\ntruncate: {read_only}\n\
rename, replace: ok ok\nafter the rename: 1600000000000000001\n\
plain read-only handle: {read_only}\nd.open, write: {denied}\nd.open, setTimes: ok\n\
by name: -1\nby name, sub-ms: 1700000000000000999\nd.open, writeAt: {read_only}\n\
d.open, truncate: {read_only}\nd.rename: ok\nby name, renamed: 1500000000000000007\n\
read-only directory, setTimes: the directory handle is read-only\n\
outside fs.write's narrowing: permission denied\ninside both: 1700000000123456789\n"
        )
    );
    assert_eq!(modified_ns(&top.join("ro.old")), 1_700_000_000_123_456_789);
    assert_eq!(std::fs::read_to_string(top.join("ro.old")).unwrap(), "keep");
    assert_eq!(mode_bits(&top.join("ro.old")), 0o400);
    assert_eq!(std::fs::read_to_string(top.join("ro")).unwrap(), "B");
    assert_eq!(modified_ns(&top.join("ro2.old")), 1_500_000_000_000_000_007);
    assert_eq!(std::fs::read_to_string(top.join("ro2.old")).unwrap(), "keep2");
    assert_eq!(mode_bits(&top.join("ro2.old")), 0o400);
}

/// The checker's rules: `setModifiedNs` takes one `int` and waits;
/// `setTimes:` is written out, needs `write: false`, and on `fs.open`
/// needs `fs.write` beside `fs.read`; on `d.open` it takes no
/// `exclusive:`, `mode:`, `owner:` or `group:`.
#[test]
fn set_modified_ns_and_set_times_check_their_arguments() {
    let dir = fresh("set-times-checks");
    let cases: [(&str, &str, &str); 9] = [
        (
            "no-write-cap",
            "fn touch[fs.read](p: str):\n  f <= fs.open(p, setTimes: true)\n  _ = f\nfn main(): pass\n",
            "`fs.open` with `setTimes: true` needs `fs.write`",
        ),
        (
            "with-write",
            "fn main[fs]():\n  f <= fs.open(\"x\", write: true, setTimes: true)\n  _ = f\n",
            "`fs.open` takes `setTimes: true` only with `write: false`",
        ),
        (
            "not-literal",
            "fn main[fs]():\n  t = true\n  f <= fs.open(\"x\", setTimes: t)\n  _ = f\n",
            "`fs.open`'s `setTimes:` must be `true` or `false`, written out",
        ),
        (
            "dir-with-write",
            "fn main[fs]():\n  d <= fs.openDir(\"top\", write: true)\n  if d is DirHandle:\n    f <= d.open(\"x\", write: true, setTimes: true)\n    _ = f\n",
            "`setTimes: true` needs `write: false`",
        ),
        (
            "dir-not-literal",
            "fn main[fs]():\n  t = true\n  d <= fs.openDir(\"top\", write: true)\n  if d is DirHandle:\n    f <= d.open(\"x\", write: false, setTimes: t)\n    _ = f\n",
            "`open`'s `setTimes:` must be `true` or `false`, written out",
        ),
        (
            "dir-exclusive",
            "fn main[fs]():\n  d <= fs.openDir(\"top\", write: true)\n  if d is DirHandle:\n    f <= d.open(\"x\", write: false, setTimes: true, exclusive: false)\n    _ = f\n",
            "`setTimes:` takes no `exclusive:`, `mode:`, `owner:` or `group:`",
        ),
        (
            "no-argument",
            "fn main[fs]():\n  f <= fs.open(\"x\", write: true)\n  if f is FileHandle:\n    r <= f.setModifiedNs()\n    _ = r\n",
            "`setModifiedNs` takes 1 arguments, found 0",
        ),
        (
            "not-int",
            "fn main[fs]():\n  f <= fs.open(\"x\", write: true)\n  if f is FileHandle:\n    r <= f.setModifiedNs(\"1\")\n    _ = r\n",
            "int",
        ),
        (
            "no-wait",
            "fn main[fs]():\n  f <= fs.open(\"x\", write: true)\n  if f is FileHandle:\n    r = f.setModifiedNs(1)\n    _ = r\n",
            "`setModifiedNs` waits for I/O",
        ),
    ];
    for (name, source, said) in cases {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["check", "--dev", "--no-fix", src.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(stderr.contains(said), "{name}: wanted {said:?} in:\n{stderr}");
    }
    // `setTimes:` out of `create:`'s place on a `DirHandle`'s `open`, with
    // `write:` left out or after `create:`, is the label error with a help
    // that says where it goes (parser.lsc, `tableOrderHelp`).
    let misplaced: [(&str, &str); 2] = [
        ("dir-no-write", "d.open(\"x\", setTimes: true)"),
        ("dir-after-create", "d.open(\"x\", write: false, create: false, setTimes: true)"),
    ];
    for (name, call) in misplaced {
        let source = format!(
            "fn main[fs]():\n  d <= fs.openDir(\"top\", write: true)\n  if d is DirHandle:\n    f <= {call}\n    _ = f\n"
        );
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", "--no-fix", src.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        for said in [
            "unexpected argument label `setTimes`",
            "help: `d.open` takes `setTimes:` right after `write: false`, in `create:`'s place, with no other label: write `d.open(\"f\", write: false, setTimes: true)`",
        ] {
            assert!(stderr.contains(said), "{name}: wanted {said:?} in:\n{stderr}");
        }
    }
    let fine = dir.join("fine.lsc");
    std::fs::write(
        &fine,
        "fn touch[fs.read, fs.write](p: str, ns: int) -> null | IoError:\n  f <= fs.open(p, setTimes: true)\n  if f is IoError: return f\n  r <= f.setModifiedNs(ns)\n  now f.close()\n  r\nfn main[fs]():\n  d <= fs.openDir(\"top\", write: true)\n  if d is DirHandle:\n    g <= d.open(\"x\", write: false, setTimes: false)\n    _ = g\n  _ <= touch(\"x\", -1)\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", "--no-fix", fine.to_str().unwrap()]);
    assert!(out.status.success(), "fine: {}", text(&out.stderr));
}

/// `setTimes:` as the third argument of any `open` but a `DirHandle`'s is
/// the parser's `$open:setTimes`, and every route the checker takes for it
/// says `unexpected argument label `setTimes``, never the internal name:
/// an own type's, a `FileHandle`'s or an interface's `open`, with the help
/// naming whose `open` it is (typer_methods.lsc, `typerMethodOf`); a
/// program module's `open`, with its help (modules.lsc, the `opened`
/// label check after the lookup); a built-in library namespace and the
/// hidden `ed25519` one (modules.lsc, before the lookup); a capability or
/// an unbound root (typer_methods.lsc, `resolveMethodCall`'s named root);
/// and a map value under `now` that is not a `DirHandle`
/// (`resolveMethodCall`'s `now m[k]` form).
#[test]
fn set_times_on_another_open_is_the_label_error() {
    let dir = fresh("set-times-labels");
    let label = "unexpected argument label `setTimes`";
    let whose = |ty: &str| {
        format!(
            "`setTimes:` is a label of a `DirHandle`'s `open`, and this `open` is `{ty}`'s: write its arguments as its own `open` takes them"
        )
    };
    let module_help = "`util.open` takes its arguments in order, with no labels".to_string();
    let util = "pub fn open(name: str, w: bool, t: bool) -> int:\n  1\n";
    let cases: Vec<(&str, String, Option<&str>, Option<String>)> = vec![
        (
            "own-type",
            "struct R:\n  n: int\n\n  fn open(self, name: str, w: bool, t: bool) -> int:\n    1\n\nfn opened(r: R) -> int:\n  r.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            Some(whose("R")),
        ),
        (
            "file-handle",
            "fn opened(f: FileHandle):\n  g = f.open(\"f\", write: false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            Some(whose("FileHandle")),
        ),
        (
            "interface",
            "interface Opener:\n  fn open(self, name: str, w: bool, t: bool) -> int\n\nfn opened(o: Opener) -> int:\n  o.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            Some(whose("Opener")),
        ),
        (
            "program-module",
            "import util\n\nfn opened() -> int:\n  util.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            Some(util),
            Some(module_help),
        ),
        (
            "library-namespace",
            "fn opened() -> int:\n  math.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            None,
        ),
        (
            "hidden-ed25519",
            "fn opened():\n  x = ed25519.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            None,
        ),
        (
            "capability",
            "fn main[proc]():\n  x = proc.open(\"f\", false, setTimes: true)\n".to_string(),
            None,
            None,
        ),
        (
            "unbound-root-field",
            "fn opened():\n  x = storage.local.open(\"f\", false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            None,
        ),
        (
            "map-value",
            "fn opened():\n  mut m = Map<str, int>()\n  now m[\"k\"].open(\"f\", write: false, setTimes: true)\n\nfn main():\n  pass\n".to_string(),
            None,
            None,
        ),
    ];
    for (name, main, module, help) in cases {
        let root = dir.join(name);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.lsc"), &main).unwrap();
        if let Some(body) = module {
            std::fs::create_dir_all(root.join("util")).unwrap();
            std::fs::write(root.join("util/util.lsc"), body).unwrap();
        }
        let out = lsc(&["check", "--dev", "--no-fix", root.join("main.lsc").to_str().unwrap()]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{main}");
        assert!(err.contains(label), "{name}: wanted {label:?} in:\n{err}");
        if let Some(help) = help {
            assert!(err.contains(&format!("help: {help}")), "{name}: wanted the help {help:?} in:\n{err}");
        }
        assert!(!err.contains("$open"), "{name}: the internal name leaked:\n{err}");
    }
}

/// Node's futimes takes seconds as a double and sets the access time too,
/// so `f.setModifiedNs` and `fs.open(..., setTimes: true)` are compile
/// errors on `--target node`, never a time other than the one asked for;
/// `setTimes: false` builds as before.
#[test]
fn node_refuses_set_modified_ns_and_set_times() {
    let dir = fresh("node-set-modified");
    let node_build = |name: &str, source: &str| {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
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
        (out, script)
    };
    let (out, script) = node_build(
        "method",
        "// targets: native, node\nfn main[fs]():\n  f <= fs.open(\"a\", write: true, create: true)\n  if f is IoError: return\n  r <= f.setModifiedNs(1)\n  _ = r\n  now f.close()\n",
    );
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "method: node build passed");
    assert!(!script.exists());
    assert!(stderr.contains("method `FileHandle.setModifiedNs`: not yet on the node target"), "{stderr}");
    assert!(stderr.contains("help: node's futimes takes seconds as a double"), "{stderr}");
    let (out, script) = node_build(
        "open",
        "// targets: native, node\nfn main[fs]():\n  f <= fs.open(\"a\", setTimes: true)\n  if f is FileHandle: now f.close()\n",
    );
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "open: node build passed");
    assert!(!script.exists());
    assert!(stderr.contains("`fs.open` with `setTimes: true` is native only"), "{stderr}");
    let (out, script) = node_build(
        "open-false",
        "// targets: native, node\nfn main[fs]():\n  f <= fs.open(\"a\", setTimes: false)\n  if f is FileHandle: now f.close()\n",
    );
    assert!(out.status.success(), "open-false: {}", text(&out.stderr));
    assert!(script.exists());
}

/// `d.removeDir(name)` removes one empty directory relative to a held
/// `DirHandle` without following symlinks or recursing. It preserves the
/// parent handle across both errors and success so `d.sync()` succeeds
/// afterward, rejects non-empty directories, files, symlinks, invalid leaf
/// names, read-only handles (including `search: true` without `write: true`),
/// and closed handles. Native only.
#[test]
fn a_dir_handle_removes_empty_directories() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r1 <= d.removeDir(\"empty\")
  print(\"empty: \" + said(r1))
  s1 <= d.sync()
  print(\"sync after ok: \" + said(s1))
  r2 <= d.removeDir(\"nonempty\")
  print(\"nonempty: \" + said(r2))
  r3 <= d.removeDir(\"file\")
  print(\"file: \" + said(r3))
  r4 <= d.removeDir(\"link-to-dir\")
  print(\"link to dir: \" + said(r4))
  r5 <= d.removeDir(\"dangling\")
  print(\"dangling: \" + said(r5))
  r6 <= d.removeDir(\"missing\")
  print(\"missing: \" + said(r6))
  r7 <= d.removeDir(\"\")
  print(\"empty name: \" + said(r7))
  r8 <= d.removeDir(\".\")
  print(\"dot: \" + said(r8))
  r9 <= d.removeDir(\"..\")
  print(\"dotdot: \" + said(r9))
  r10 <= d.removeDir(\"a/b\")
  print(\"slash: \" + said(r10))
  r11 <= d.removeDir(\"a\\u{{0}}b\")
  print(\"nul: \" + said(r11))
  r12 <= d.removeDir(\"empty2\")
  print(\"empty2 after errors: \" + said(r12))
  s2 <= d.sync()
  print(\"sync after empty2: \" + said(s2))
  now d.close()
  r13 <= d.removeDir(\"keep\")
  print(\"closed: \" + said(r13))
  ro <= fs.openDir(root + \"/top\", write: false)
  if ro is IoError:
    print(\"openDir ro: \" + ro.message)
    return
  q1 <= ro.removeDir(\"keep\")
  print(\"read-only: \" + said(q1))
  now ro.close()
  sr <= fs.openDir(root + \"/top\", search: true)
  if sr is IoError:
    print(\"openDir search: \" + sr.message)
    return
  q2 <= sr.removeDir(\"keep\")
  print(\"search read-only: \" + said(q2))
  now sr.close()
"
    );
    same(
        "dir-remove-dir",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            std::fs::create_dir(top.join("empty")).unwrap();
            std::fs::create_dir(top.join("empty2")).unwrap();
            std::fs::create_dir(top.join("keep")).unwrap();
            std::fs::create_dir(top.join("target")).unwrap();
            std::fs::create_dir(top.join("nonempty")).unwrap();
            std::fs::write(top.join("nonempty").join("child"), "keep").unwrap();
            std::fs::write(top.join("file"), "data").unwrap();
            std::os::unix::fs::symlink("target", top.join("link-to-dir")).unwrap();
            std::os::unix::fs::symlink("nowhere", top.join("dangling")).unwrap();
        },
        |_| {
            "empty: ok\nsync after ok: ok\n\
nonempty: NotEmptyError not empty\n\
file: NotDirError not a directory\n\
link to dir: IsLinkError is a symbolic link\n\
dangling: IsLinkError is a symbolic link\n\
missing: NotFoundError not found\n\
empty name: InvalidError not a single name\n\
dot: InvalidError not a single name\n\
dotdot: InvalidError not a single name\n\
slash: InvalidError not a single name\n\
nul: InvalidError not a single name\n\
empty2 after errors: ok\nsync after empty2: ok\n\
closed: ClosedError the directory handle is closed\n\
read-only: InvalidError the directory handle is read-only\n\
search read-only: InvalidError the directory handle is read-only\n"
                .to_string()
        },
        |root, _| {
            let top = root.join("top");
            assert!(std::fs::symlink_metadata(top.join("empty")).is_err(), "empty removed");
            assert!(std::fs::symlink_metadata(top.join("empty2")).is_err(), "empty2 removed");
            assert!(top.join("keep").is_dir(), "keep untouched");
            assert!(top.join("target").is_dir(), "symlink target untouched");
            assert!(
                std::fs::symlink_metadata(top.join("link-to-dir")).unwrap().file_type().is_symlink(),
                "link-to-dir untouched"
            );
            assert!(
                std::fs::symlink_metadata(top.join("dangling")).unwrap().file_type().is_symlink(),
                "dangling untouched"
            );
            assert_eq!(std::fs::read_to_string(top.join("nonempty").join("child")).unwrap(), "keep");
            assert_eq!(std::fs::read_to_string(top.join("file")).unwrap(), "data");
        },
    );
}

/// Renaming the parent directory after `fs.openDir` and creating a new
/// directory at its original path does not redirect `d.removeDir`: it
/// removes the child in the moved held directory, never at the old path.
#[test]
fn a_dir_handle_remove_dir_tracks_a_moved_parent() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/held\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  moved <= fs.rename(root + \"/held\", root + \"/moved\")
  print(\"rename parent: \" + said(moved))
  made <= fs.makeDir(root + \"/held\", mode: 0o755)
  print(\"recreate old path: \" + said(made))
  decoy <= fs.makeDir(root + \"/held/sub\", mode: 0o755)
  print(\"recreate decoy sub: \" + said(decoy))
  r <= d.removeDir(\"sub\")
  print(\"removeDir: \" + said(r))
  s <= d.sync()
  print(\"sync: \" + said(s))
  now d.close()
"
    );
    same(
        "dir-remove-dir-moved-parent",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir_all(root.join("held").join("sub")).unwrap();
        },
        |_| {
            "rename parent: ok\nrecreate old path: ok\nrecreate decoy sub: ok\nremoveDir: ok\nsync: ok\n"
                .to_string()
        },
        |root, _| {
            assert!(
                std::fs::symlink_metadata(root.join("moved").join("sub")).is_err(),
                "moved/sub was removed through held fd"
            );
            assert!(root.join("held").join("sub").is_dir(), "old path decoy sub stayed intact");
        },
    );
}

/// `d.removeDir(name, device: d, inode: i)` removes only when the leaf is a
/// plain directory with matching `(st_dev, st_ino)`; mismatches and replaced
/// directories fail cleanly without removing anything, and non-directories
/// are still refused even when their own `(device, inode)` are passed.
#[test]
fn a_dir_handle_remove_dir_checks_expected_identity() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  ti <= d.infoAt(\"target\")
  if ti is IoError:
    print(\"info target: \" + ti.message)
    return
  ok_r <= d.removeDir(\"target\", device: ti.device, inode: ti.inode)
  print(\"match: \" + said(ok_r))
  ki <= d.infoAt(\"keep\")
  if ki is IoError:
    print(\"info keep: \" + ki.message)
    return
  bad_dev <= d.removeDir(\"keep\", device: ki.device.add(1, wrap), inode: ki.inode)
  print(\"bad dev: \" + said(bad_dev))
  bad_ino <= d.removeDir(\"keep\", device: ki.device, inode: ki.inode.add(1, wrap))
  print(\"bad ino: \" + said(bad_ino))
  si <= d.infoAt(\"swap\")
  if si is IoError:
    print(\"info swap: \" + si.message)
    return
  _ <= d.rename(\"swap\", \"swap-old\")
  _ <= d.rename(\"fresh\", \"swap\")
  replaced <= d.removeDir(\"swap\", device: si.device, inode: si.inode)
  print(\"replaced: \" + said(replaced))
  li <= d.infoAt(\"link\")
  if li is IoError:
    print(\"info link: \" + li.message)
    return
  pinned_link <= d.removeDir(\"link\", device: li.device, inode: li.inode)
  print(\"pinned link: \" + said(pinned_link))
  fi <= d.infoAt(\"file\")
  if fi is IoError:
    print(\"info file: \" + fi.message)
    return
  pinned_file <= d.removeDir(\"file\", device: fi.device, inode: fi.inode)
  print(\"pinned file: \" + said(pinned_file))
  synced <= d.sync()
  print(\"sync: \" + said(synced))
  now d.close()
"
    );
    same(
        "dir-remove-dir-identity",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            std::fs::create_dir(top.join("target")).unwrap();
            std::fs::create_dir(top.join("keep")).unwrap();
            std::fs::create_dir(top.join("swap")).unwrap();
            std::fs::create_dir(top.join("fresh")).unwrap();
            std::fs::create_dir(top.join("real")).unwrap();
            std::os::unix::fs::symlink("real", top.join("link")).unwrap();
            std::fs::write(top.join("file"), "hi").unwrap();
        },
        |_| {
            "match: ok\n\
bad dev: OtherIoError not the expected directory: its device or inode differs\n\
bad ino: OtherIoError not the expected directory: its device or inode differs\n\
replaced: OtherIoError not the expected directory: its device or inode differs\n\
pinned link: IsLinkError is a symbolic link\n\
pinned file: NotDirError not a directory\n\
sync: ok\n"
                .to_string()
        },
        |root, _| {
            let top = root.join("top");
            assert!(std::fs::symlink_metadata(top.join("target")).is_err(), "target removed");
            assert!(top.join("keep").is_dir(), "keep untouched");
            assert!(top.join("swap").is_dir(), "replacement swap untouched");
            assert!(top.join("swap-old").is_dir(), "swap-old untouched");
            assert!(top.join("real").is_dir(), "real untouched");
            assert!(std::fs::symlink_metadata(top.join("link")).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_to_string(top.join("file")).unwrap(), "hi");
        },
    );
}

/// On a directory with write+search but no read (0o311), a `write: true,
/// search: true` handle removes an empty child with `removeDir` (matching
/// `makeDir`, `rename` and `remove`), while on a 0o111 directory (no write)
/// it fails with `PermissionError`. Skipped as root.
#[test]
fn a_dir_handle_remove_dir_respects_search_handle_mode() {
    let uid = Command::new("id").arg("-u").output().unwrap();
    if text(&uid.stdout).trim() == "0" {
        eprintln!("removeDir search mode: skipped as root");
        return;
    }
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  w <= fs.openDir(root + \"/w\", write: true, search: true)
  if w is IoError:
    print(\"open w: \" + w.message)
    return
  rw <= w.removeDir(\"c\")
  print(\"w 0311: \" + said(rw))
  now w.close()
  s <= fs.openDir(root + \"/s\", write: true, search: true)
  if s is IoError:
    print(\"open s: \" + s.message)
    return
  rs <= s.removeDir(\"c\")
  print(\"s 0111: \" + said(rs))
  now s.close()
"
    );
    let binary = build_native("dir-remove-dir-search", &source);
    let root = fresh("dir-remove-dir-search");
    let w = root.join("w");
    let s = root.join("s");
    std::fs::create_dir_all(w.join("c")).unwrap();
    std::fs::create_dir_all(s.join("c")).unwrap();
    std::fs::set_permissions(&w, std::fs::Permissions::from_mode(0o311)).unwrap();
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o111)).unwrap();
    let out = run(&[binary], &root, 0o022);
    std::fs::set_permissions(&w, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "w 0311: ok\ns 0111: PermissionError permission denied\n");
    assert!(std::fs::symlink_metadata(w.join("c")).is_err(), "w/c removed");
    assert!(s.join("c").is_dir(), "s/c untouched");
}

/// `d.removeDir`'s uncertain contract on Linux: only EIO and EINTR from
/// unlinkat(AT_REMOVEDIR) are `UncertainError` (and EINTR is never retried);
/// both ENOTEMPTY and EEXIST map to `NotEmptyError`, and every other errno is
/// definite.
#[cfg(target_os = "linux")]
#[test]
fn remove_dir_is_uncertain_only_on_eio_and_eintr() {
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r <= d.removeDir(\"e\")
  print(\"removeDir: \" + said(r))
  now d.close()
"
    );
    let binary = build_native("remove-dir-uncertain", &source);
    let cases: [(&str, u32, &str); 9] = [
        ("EIO", 5, "removeDir: UncertainError uncertain: input/output error (EIO)\n"),
        ("EINTR", 4, "removeDir: UncertainError uncertain: interrupted system call (EINTR)\n"),
        ("ENOTEMPTY", 39, "removeDir: NotEmptyError not empty\n"),
        ("EEXIST", 17, "removeDir: NotEmptyError not empty\n"),
        ("ENOTDIR", 20, "removeDir: NotDirError not a directory\n"),
        ("EACCES", 13, "removeDir: PermissionError permission denied\n"),
        ("EPERM", 1, "removeDir: PermissionError permission denied\n"),
        ("EROFS", 30, "removeDir: OtherIoError I/O failed: read-only file system (EROFS)\n"),
        ("EBUSY", 16, "removeDir: OtherIoError I/O failed: device or resource busy (EBUSY)\n"),
    ];
    for (name, errno, expected) in cases {
        let root = fresh("remove-dir-uncertain-case");
        std::fs::create_dir_all(root.join("top").join("e")).unwrap();
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear();
        let out = run_command(refusing(command, unlink_call(), errno));
        assert_eq!(text(&out.stdout), expected, "{name}: stderr: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{name}: exit status");
        assert!(root.join("top").join("e").is_dir(), "{name}: e not removed");
    }
}

/// The checker enforces `d.removeDir`'s wait, receiver, arity, labels, types,
/// `fs.write` open requirement, `builtinWins`, user `removeDir` method
/// preservation, node refusal, and cross-builds for macOS arm64 and Linux
/// arm64.
#[test]
fn the_checker_and_node_hold_dir_remove_dir_rules() {
    let dir = fresh("dir-remove-dir-rules");
    for (name, body, said) in [
        ("missing-wait", "d.removeDir(\"x\")", "`removeDir` waits for I/O"),
        (
            "now-receiver",
            "_ <= now d.removeDir(\"x\")",
            "this method does not change its receiver; remove `now`",
        ),
        ("zero-args", "_ <= d.removeDir()", "`removeDir` takes `name`, then optional `device:` and `inode:`"),
        (
            "device-only",
            "_ <= d.removeDir(\"x\", device: 1)",
            "`removeDir` takes `device:` and `inode:` together",
        ),
        (
            "inode-only",
            "_ <= d.removeDir(\"x\", inode: 2)",
            "`removeDir` takes `device:` and `inode:` together",
        ),
        (
            "unlabeled-pair",
            "_ <= d.removeDir(\"x\", 1, 2)",
            "`removeDir` requires the `device:` and `inode:` labels",
        ),
        (
            "swapped-labels",
            "_ <= d.removeDir(\"x\", inode: 2, device: 1)",
            "`device:` must come before `inode:`",
        ),
        ("dup-device", "_ <= d.removeDir(\"x\", device: 1, device: 2)", "`device:` is given twice"),
        ("dup-inode", "_ <= d.removeDir(\"x\", inode: 1, inode: 2)", "`inode:` is given twice"),
        (
            "null-device",
            "_ <= d.removeDir(\"x\", device: null, inode: 2)",
            "`device:` takes an `int` from `d.infoAt`, not `null`",
        ),
        (
            "null-inode",
            "_ <= d.removeDir(\"x\", device: 1, inode: null)",
            "`inode:` takes an `int` from `d.infoAt`, not `null`",
        ),
        ("bad-label", "_ <= d.removeDir(\"x\", foo: 1)", "unexpected argument label `foo`"),
        ("bad-device-type", "_ <= d.removeDir(\"x\", device: \"1\", inode: 2)", "expected `int`"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!(
            "fn main[fs]():\n  o <= fs.openDir(\".\", write: true)\n  if o is IoError: return\n  d = o\n  {body}\n"
        );
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(text(&out.stderr).contains(said), "{name}: {}", text(&out.stderr));
    }
    // Missing `fs.write` capability cannot open a writable `DirHandle`, while
    // a helper taking a `DirHandle` needs no capability of its own.
    let no_write = dir.join("no-write-cap.lsc");
    std::fs::write(
        &no_write,
        "fn dropChild(d: DirHandle) -> null | IoError:\n  r <= d.removeDir(\"x\")\n  r\n\nfn main[fs.read]():\n  o <= fs.openDir(\".\", write: true)\n  if o is DirHandle: _ <= dropChild(o)\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", no_write.to_str().unwrap()]);
    assert!(!out.status.success(), "fs.openDir(write: true) under fs.read alone passed");
    assert!(text(&out.stderr).contains("fs.write"), "{}", text(&out.stderr));

    // A helper taking `DirHandle` compiles with no capability list, and a
    // user struct's own `removeDir` method keeps its parameters.
    let user_method = dir.join("user-remove-dir.lsc");
    std::fs::write(
        &user_method,
        "struct Store:\n  tag: str\n\n  fn removeDir(self, name: str, count: int) -> str:\n    self.tag + name + count.text()\n\nfn dropChild(d: DirHandle) -> null | IoError:\n  r <= d.removeDir(\"x\")\n  r\n\nfn main():\n  s = Store(tag: \"k\")\n  _ = s.removeDir(\"a\", 3)\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", user_method.to_str().unwrap()]);
    assert!(out.status.success(), "user removeDir & capability-free helper: {}", text(&out.stderr));

    // Root module's `fn removeDir(d: DirHandle)` gets `builtinWins`' error.
    let own_fn = dir.join("own-fn-remove-dir.lsc");
    std::fs::write(
        &own_fn,
        "fn removeDir(d: DirHandle, name: str) -> int:\n  0\n\nfn main[fs]():\n  d <= fs.openDir(\".\", write: true)\n  if d is DirHandle:\n    _ <= d.removeDir(\"x\")\n    now d.close()\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", own_fn.to_str().unwrap()]);
    assert!(!out.status.success(), "own fn removeDir(d: DirHandle) passed");
    assert!(
        text(&out.stderr)
            .contains("is `DirHandle`'s built-in method `removeDir`, not your function `removeDir`"),
        "{}",
        text(&out.stderr)
    );

    // Node target refuses `d.removeDir` at compile time.
    let node_src = dir.join("node-remove-dir.lsc");
    std::fs::write(
        &node_src,
        "fn dropChild(d: DirHandle) -> null | IoError:\n  r <= d.removeDir(\"x\")\n  r\n\nfn main():\n  pass\n",
    )
    .unwrap();
    let node_out = dir.join("node-remove-dir.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        node_src.to_str().unwrap(),
        "-o",
        node_out.to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "d.removeDir built for node");
    assert!(
        text(&out.stderr)
            .contains("`d.removeDir` is native only: node has no openat call, so it has no `DirHandle`"),
        "{}",
        text(&out.stderr)
    );
    assert!(!node_out.exists(), "node build wrote a script");

    // Cross-build for Apple Silicon macOS and Linux arm64 so both platform
    // `AT_REMOVEDIR` constants and `stat` layouts compile and link cleanly.
    let cross_src = dir.join("cross-remove-dir.lsc");
    std::fs::write(
        &cross_src,
        "fn main[fs]():\n  d <= fs.openDir(\".\", write: true)\n  if d is IoError: return\n  _ <= d.removeDir(\"a\")\n  _ <= d.removeDir(\"b\", device: 1, inode: 2)\n  _ <= d.sync()\n  now d.close()\n",
    )
    .unwrap();
    for target in ["arm64-macos", "arm64-linux"] {
        let bin = dir.join(format!("cross-{target}"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            target,
            cross_src.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "cross-build {target}: {}", text(&out.stderr));
    }
}

/// `d.chmod(name, mode: m)` sets permissions on files and directories
/// (including recovering mode-000 files and directories) relative to the held
/// descriptor, refuses symbolic links without modifying their targets, rejects
/// invalid single names and out-of-range runtime modes, and enforces
/// `write: true` and open-handle checks. Native only.
#[test]
fn a_dir_handle_chmods_entries_without_following_links() {
    let source = format!(
        "{NAME_HELPERS}fn dynamicMode(m: int) -> int:
  m

fn modeOf(d: DirHandle, name: str) -> str:
  info <= d.infoAt(name)
  if info is IoError: return \"err:\" + info.message
  info.mode.text()

fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r1 <= d.chmod(\"file\", mode: 0o600)
  m1 <= modeOf(d, \"file\")
  print(\"file 0600: \" + said(r1) + \" mode=\" + m1)
  r2 <= d.chmod(\"file\", mode: 0o750)
  m2 <= modeOf(d, \"file\")
  print(\"file 0750: \" + said(r2) + \" mode=\" + m2)
  r3 <= d.chmod(\"sealed\", mode: 0o700)
  m3 <= modeOf(d, \"sealed\")
  print(\"sealed 0700: \" + said(r3) + \" mode=\" + m3)
  r4 <= d.chmod(\"zero-file\", mode: 0o600)
  m4 <= modeOf(d, \"zero-file\")
  print(\"zero-file 0600: \" + said(r4) + \" mode=\" + m4)
  r5 <= d.chmod(\"zero-dir\", mode: 0o700)
  m5 <= modeOf(d, \"zero-dir\")
  print(\"zero-dir 0700: \" + said(r5) + \" mode=\" + m5)
  r6 <= d.chmod(\"link\", mode: 0o777)
  m6 <= modeOf(d, \"target\")
  print(\"link: \" + said(r6) + \" target=\" + m6)
  r7 <= d.chmod(\"dangling\", mode: 0o600)
  print(\"dangling: \" + said(r7))
  r8 <= d.chmod(\"missing\", mode: 0o600)
  print(\"missing: \" + said(r8))
  r9 <= d.chmod(\"\", mode: 0o600)
  print(\"empty: \" + said(r9))
  r10 <= d.chmod(\".\", mode: 0o600)
  print(\"dot: \" + said(r10))
  r11 <= d.chmod(\"..\", mode: 0o600)
  print(\"dotdot: \" + said(r11))
  r12 <= d.chmod(\"a/b\", mode: 0o600)
  print(\"slash: \" + said(r12))
  r13 <= d.chmod(\"a\\u{{0}}b\", mode: 0o600)
  print(\"nul: \" + said(r13))
  r14 <= d.chmod(\"file\", mode: dynamicMode(-1))
  print(\"neg mode: \" + said(r14))
  r15 <= d.chmod(\"file\", mode: dynamicMode(4096))
  print(\"big mode: \" + said(r15))
  now d.close()
  r16 <= d.chmod(\"file\", mode: 0o644)
  print(\"closed: \" + said(r16))
  ro <= fs.openDir(root + \"/top\", write: false)
  if ro is IoError:
    print(\"openDir ro: \" + ro.message)
    return
  q1 <= ro.chmod(\"file\", mode: 0o644)
  print(\"read-only: \" + said(q1))
  now ro.close()
  sr <= fs.openDir(root + \"/top\", search: true)
  if sr is IoError:
    print(\"openDir sr: \" + sr.message)
    return
  q2 <= sr.chmod(\"file\", mode: 0o644)
  print(\"search read-only: \" + said(q2))
  now sr.close()
"
    );
    same(
        "dir-chmod",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let top = root.join("top");
            std::fs::create_dir(&top).unwrap();
            std::fs::write(top.join("file"), "data").unwrap();
            std::fs::set_permissions(top.join("file"), std::fs::Permissions::from_mode(0o644)).unwrap();
            std::fs::create_dir(top.join("sealed")).unwrap();
            std::fs::set_permissions(top.join("sealed"), std::fs::Permissions::from_mode(0o500)).unwrap();
            std::fs::write(top.join("zero-file"), "secret").unwrap();
            std::fs::set_permissions(top.join("zero-file"), std::fs::Permissions::from_mode(0o000)).unwrap();
            std::fs::create_dir(top.join("zero-dir")).unwrap();
            std::fs::set_permissions(top.join("zero-dir"), std::fs::Permissions::from_mode(0o000)).unwrap();
            std::fs::write(top.join("target"), "keep").unwrap();
            std::fs::set_permissions(top.join("target"), std::fs::Permissions::from_mode(0o600)).unwrap();
            std::os::unix::fs::symlink("target", top.join("link")).unwrap();
            std::os::unix::fs::symlink("nowhere", top.join("dangling")).unwrap();
        },
        |_| {
            "file 0600: ok mode=384\n\
file 0750: ok mode=488\n\
sealed 0700: ok mode=448\n\
zero-file 0600: ok mode=384\n\
zero-dir 0700: ok mode=448\n\
link: IsLinkError is a symbolic link target=384\n\
dangling: IsLinkError is a symbolic link\n\
missing: NotFoundError not found\n\
empty: InvalidError not a single name\n\
dot: InvalidError not a single name\n\
dotdot: InvalidError not a single name\n\
slash: InvalidError not a single name\n\
nul: InvalidError not a single name\n\
neg mode: InvalidError mode must be in 0..0o7777\n\
big mode: InvalidError mode must be in 0..0o7777\n\
closed: ClosedError the directory handle is closed\n\
read-only: InvalidError the directory handle is read-only\n\
search read-only: InvalidError the directory handle is read-only\n"
                .to_string()
        },
        |root, _| {
            let top = root.join("top");
            assert_eq!(std::fs::metadata(top.join("file")).unwrap().permissions().mode() & 0o7777, 0o750);
            assert_eq!(std::fs::metadata(top.join("sealed")).unwrap().permissions().mode() & 0o7777, 0o700);
            assert_eq!(
                std::fs::metadata(top.join("zero-file")).unwrap().permissions().mode() & 0o7777,
                0o600
            );
            assert_eq!(std::fs::metadata(top.join("zero-dir")).unwrap().permissions().mode() & 0o7777, 0o700);
            assert_eq!(std::fs::metadata(top.join("target")).unwrap().permissions().mode() & 0o7777, 0o600);
        },
    );
}

/// Renaming the held parent directory after `fs.openDir` and recreating a
/// decoy directory at its original path never redirects `d.chmod`: the entries
/// inside the moved held directory change mode, and the decoys stay untouched.
#[test]
fn a_dir_handle_chmod_tracks_a_moved_parent() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/held\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  _ <= fs.rename(root + \"/held\", root + \"/moved\")
  _ <= fs.makeDir(root + \"/held\", mode: 0o755)
  _ <= fs.writeText(root + \"/held/target\", \"decoy\")
  _ <= fs.chmod(root + \"/held/target\", mode: 0o644)
  _ <= fs.makeDir(root + \"/held/sealed\", mode: 0o500)
  r1 <= d.chmod(\"target\", mode: 0o600)
  print(\"chmod target: \" + said(r1))
  r2 <= d.chmod(\"sealed\", mode: 0o700)
  print(\"chmod sealed: \" + said(r2))
  now d.close()
"
    );
    same(
        "dir-chmod-moved-parent",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let held = root.join("held");
            std::fs::create_dir(&held).unwrap();
            std::fs::write(held.join("target"), "real").unwrap();
            std::fs::set_permissions(held.join("target"), std::fs::Permissions::from_mode(0o644)).unwrap();
            std::fs::create_dir(held.join("sealed")).unwrap();
            std::fs::set_permissions(held.join("sealed"), std::fs::Permissions::from_mode(0o500)).unwrap();
        },
        |_| "chmod target: ok\nchmod sealed: ok\n".to_string(),
        |root, _| {
            assert_eq!(
                std::fs::metadata(root.join("moved").join("target")).unwrap().permissions().mode() & 0o7777,
                0o600
            );
            assert_eq!(
                std::fs::metadata(root.join("moved").join("sealed")).unwrap().permissions().mode() & 0o7777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(root.join("held").join("target")).unwrap().permissions().mode() & 0o7777,
                0o644
            );
            assert_eq!(
                std::fs::metadata(root.join("held").join("sealed")).unwrap().permissions().mode() & 0o7777,
                0o500
            );
            // Restore decoy sealed dir mode so tempdir cleanup succeeds.
            let _ = std::fs::set_permissions(
                root.join("held").join("sealed"),
                std::fs::Permissions::from_mode(0o700),
            );
        },
    );
}

/// `d.chmod`'s uncertain contract and pre-6.6 Linux fallback: EIO and EINTR
/// from `fchmodat2` are `UncertainError` (never retried), other errnos are
/// definite, `EOPNOTSUPP` on a non-link is `UnsupportedError`, and `ENOSYS`
/// falls back cleanly to `openat`+`fchmod` / `O_PATH`+`/proc/self/fd` (still
/// handling mode-000 entries and refusing symlinks).
#[cfg(target_os = "linux")]
#[test]
fn dir_chmod_is_uncertain_only_on_eio_and_eintr() {
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r <= d.chmod(\"f\", mode: 0o600)
  print(\"chmod: \" + said(r))
  now d.close()
"
    );
    let binary = build_native("dir-chmod-uncertain", &source);
    let cases: [(&str, u32, &str); 7] = [
        ("EIO", 5, "chmod: UncertainError uncertain: input/output error (EIO)\n"),
        ("EINTR", 4, "chmod: UncertainError uncertain: interrupted system call (EINTR)\n"),
        ("EPERM", 1, "chmod: PermissionError permission denied\n"),
        ("EACCES", 13, "chmod: PermissionError permission denied\n"),
        ("EROFS", 30, "chmod: OtherIoError I/O failed: read-only file system (EROFS)\n"),
        ("EOPNOTSUPP", 95, "chmod: UnsupportedError not supported by the file system\n"),
        ("ENOMEM", 12, "chmod: OtherIoError I/O failed: cannot allocate memory (ENOMEM)\n"),
    ];
    for (name, errno, expected) in cases {
        let root = fresh("dir-chmod-uncertain-case");
        let top = root.join("top");
        std::fs::create_dir(&top).unwrap();
        std::fs::write(top.join("f"), "hi").unwrap();
        std::fs::set_permissions(top.join("f"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear();
        let out = run_command(refusing(command, syscall_numbers::fchmodat2(), errno));
        assert_eq!(text(&out.stdout), expected, "{name}: stderr: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{name}: exit status");
        assert_eq!(
            std::fs::metadata(top.join("f")).unwrap().permissions().mode() & 0o7777,
            0o644,
            "{name}: mode unchanged"
        );
    }

    // With fchmodat2 returning ENOSYS (pre-6.6 Linux), regular files, mode-000
    // files, and mode-000 directories still chmod cleanly without following links.
    let fb_source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r1 <= d.chmod(\"f\", mode: 0o600)
  print(\"f: \" + said(r1))
  r2 <= d.chmod(\"zfile\", mode: 0o600)
  print(\"zfile: \" + said(r2))
  r3 <= d.chmod(\"zdir\", mode: 0o700)
  print(\"zdir: \" + said(r3))
  r4 <= d.chmod(\"link\", mode: 0o777)
  print(\"link: \" + said(r4))
  now d.close()
"
    );
    let fb_bin = build_native("dir-chmod-enosys-fallback", &fb_source);
    let root = fresh("dir-chmod-enosys");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::fs::write(top.join("f"), "hi").unwrap();
    std::fs::set_permissions(top.join("f"), std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(top.join("zfile"), "zero").unwrap();
    std::fs::set_permissions(top.join("zfile"), std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::create_dir(top.join("zdir")).unwrap();
    std::fs::set_permissions(top.join("zdir"), std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::write(top.join("target"), "keep").unwrap();
    std::fs::set_permissions(top.join("target"), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink("target", top.join("link")).unwrap();
    let mut command = Command::new(&fb_bin);
    command.arg(&root).current_dir(&root).env_clear();
    let out = run_command(refusing(command, syscall_numbers::fchmodat2(), 38));
    assert_eq!(out.status.code(), Some(0), "ENOSYS fallback stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "f: ok\nzfile: ok\nzdir: ok\nlink: IsLinkError is a symbolic link\n");
    assert_eq!(std::fs::metadata(top.join("f")).unwrap().permissions().mode() & 0o7777, 0o600);
    assert_eq!(std::fs::metadata(top.join("zfile")).unwrap().permissions().mode() & 0o7777, 0o600);
    assert_eq!(std::fs::metadata(top.join("zdir")).unwrap().permissions().mode() & 0o7777, 0o700);
    assert_eq!(std::fs::metadata(top.join("target")).unwrap().permissions().mode() & 0o7777, 0o600);
}

/// Tests the shared `lsc.io.chmod_at` hook paths through `d.chmod`:
/// 1. `LSC_TEST_NO_FCHMODAT2` + `LSC_TEST_NO_PROC`: mode-000 entries fail with
///    `OtherIoError` ("can't change the mode without fchmodat2 or /proc") and
///    their modes stay unchanged.
/// 2. `LSC_TEST_SLOW_CHMOD` (default `fchmodat2` path): a symlink swapped in
///    after the `fstatat` precheck hits `fchmodat2`'s `EOPNOTSUPP` ->
///    `refusedMode` -> `IsLinkError`, leaving the link target untouched.
/// 3. `LSC_TEST_NO_FCHMODAT2` + `LSC_TEST_SLOW_CHMOD` (pre-6.6 fallback):
///    (a) a symlink swapped in after the precheck hits the `O_PATH` `fstat`
///    link check (`IsLinkError`, link target untouched);
///    (b) a symlink swapped in after `O_PATH` `fstat` on a mode-000 file
///    chmods only the held inode via `/proc/self/fd`, leaving the link target
///    untouched.
#[cfg(target_os = "linux")]
#[test]
fn dir_chmod_no_proc_and_raced_symlink_paths() {
    let build_hooked = |name: &str, source: &str| -> PathBuf {
        let dir = fresh(&format!("{name}-build"));
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out_bin = dir.join(name);
        let built = lsc(&[
            "build",
            "--dev",
            "--test-clock-hook",
            src.to_str().unwrap(),
            "-o",
            out_bin.to_str().unwrap(),
        ]);
        assert!(built.status.success(), "{name}: build: {}", text(&built.stderr));
        out_bin
    };

    // 1. No-/proc branch (code 48) on mode-000 file and directory.
    let no_proc_source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r1 <= d.chmod(\"shut-file\", mode: 0o600)
  print(\"shut-file: \" + said(r1))
  r2 <= d.chmod(\"shut-dir\", mode: 0o700)
  print(\"shut-dir: \" + said(r2))
  r3 <= d.chmod(\"link\", mode: 0o777)
  print(\"link: \" + said(r3))
  now d.close()
"
    );
    let no_proc_bin = build_hooked("dir-chmod-no-proc", &no_proc_source);
    let root = fresh("dir-chmod-no-proc-run");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::fs::write(top.join("shut-file"), "zero").unwrap();
    std::fs::set_permissions(top.join("shut-file"), std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::create_dir(top.join("shut-dir")).unwrap();
    std::fs::set_permissions(top.join("shut-dir"), std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::write(top.join("target"), "keep").unwrap();
    std::fs::set_permissions(top.join("target"), std::fs::Permissions::from_mode(0o400)).unwrap();
    std::os::unix::fs::symlink("target", top.join("link")).unwrap();
    let mut cmd = Command::new(&no_proc_bin);
    cmd.arg(&root)
        .current_dir(&root)
        .env_clear()
        .env("LSC_TEST_NO_FCHMODAT2", "1")
        .env("LSC_TEST_NO_PROC", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "no-proc stderr: {}", text(&out.stderr));
    let expected_no_proc = "OtherIoError can't change the mode without fchmodat2 or /proc";
    assert_eq!(
        text(&out.stdout),
        format!(
            "shut-file: {expected_no_proc}\nshut-dir: {expected_no_proc}\nlink: IsLinkError is a symbolic link\n"
        )
    );
    assert_eq!(std::fs::metadata(top.join("shut-file")).unwrap().permissions().mode() & 0o7777, 0o000);
    assert_eq!(std::fs::metadata(top.join("shut-dir")).unwrap().permissions().mode() & 0o7777, 0o000);
    assert_eq!(std::fs::metadata(top.join("target")).unwrap().permissions().mode() & 0o7777, 0o400);
    // Restore mode so tempdir cleanup can remove the directory.
    let _ = std::fs::set_permissions(top.join("shut-dir"), std::fs::Permissions::from_mode(0o700));

    // 1b. Non-regular, non-directory entries (FIFO) skip O_RDONLY open and go
    // straight to O_PATH on pre-6.6 kernels for both `d.chmod` and `fs.chmod`:
    // succeeds under LSC_TEST_NO_FCHMODAT2 alone, and fails with code 48 under
    // LSC_TEST_NO_FCHMODAT2 + LSC_TEST_NO_PROC (which only fires if the FIFO
    // was never opened O_RDONLY).
    let fifo_source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  r1 <= d.chmod(\"p1\", mode: 0o600)
  print(\"dir-fifo: \" + said(r1))
  r2 <= fs.chmod(root + \"/top/p2\", mode: 0o600)
  print(\"fs-fifo: \" + said(r2))
  now d.close()
"
    );
    let fifo_bin = build_hooked("dir-chmod-fifo", &fifo_source);
    let make_fifos = |tag: &str| {
        let root = fresh(tag);
        let top = root.join("top");
        std::fs::create_dir(&top).unwrap();
        for name in ["p1", "p2"] {
            let path = top.join(name);
            let status = Command::new("mkfifo").arg(&path).status().unwrap();
            assert!(status.success(), "mkfifo {name}");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        (root, top)
    };
    let (root, top) = make_fifos("dir-chmod-fifo-ok");
    let mut cmd = Command::new(&fifo_bin);
    cmd.arg(&root).current_dir(&root).env_clear().env("LSC_TEST_NO_FCHMODAT2", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "fifo ok stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "dir-fifo: ok\nfs-fifo: ok\n");
    assert_eq!(std::fs::metadata(top.join("p1")).unwrap().permissions().mode() & 0o7777, 0o600);
    assert_eq!(std::fs::metadata(top.join("p2")).unwrap().permissions().mode() & 0o7777, 0o600);

    let (root, top) = make_fifos("dir-chmod-fifo-no-proc");
    let mut cmd = Command::new(&fifo_bin);
    cmd.arg(&root)
        .current_dir(&root)
        .env_clear()
        .env("LSC_TEST_NO_FCHMODAT2", "1")
        .env("LSC_TEST_NO_PROC", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "fifo no-proc stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), format!("dir-fifo: {expected_no_proc}\nfs-fifo: {expected_no_proc}\n"));
    assert_eq!(std::fs::metadata(top.join("p1")).unwrap().permissions().mode() & 0o7777, 0o644);
    assert_eq!(std::fs::metadata(top.join("p2")).unwrap().permissions().mode() & 0o7777, 0o644);

    // 2 & 3. Raced-symlink swaps using LSC_TEST_SLOW_CHMOD:
    // args: the delay in ms first, then the root (4 = between precheck fstatat
    // and fchmodat2 / O_PATH open; 14 = between O_PATH fstat and /proc/self/fd).
    let race_source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log, clock, task]():
  d <= fs.openDir(rootOf() + \"/top\", write: true)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  delay_text = args.list().get(0) ?: \"4\"
  delay = if delay_text == \"14\": 14 else: 4
  let i = 0
  while i < 8:
    sw = \"sw_\" + i.text()
    lk = \"link_\" + i.text()
    c = task d.chmod(sw, mode: 0o600)
    <= clock.sleepMs(delay)
    _ <= d.rename(lk, sw)
    r <= c
    print(said(r))
    now i = i + 1
  now d.close()
"
    );
    let race_bin = build_hooked("dir-chmod-race", &race_source);

    // 2. Default fchmodat2 path: symlink swapped in after precheck -> EOPNOTSUPP -> refusedMode -> IsLinkError.
    let root = fresh("dir-chmod-race-fchmodat2");
    let top = root.join("top");
    let outside = root.join("outside");
    std::fs::create_dir(&top).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let target = outside.join("target");
    std::fs::write(&target, "keep").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o400)).unwrap();
    for i in 0..8 {
        std::fs::write(top.join(format!("sw_{i}")), "f").unwrap();
        std::fs::set_permissions(top.join(format!("sw_{i}")), std::fs::Permissions::from_mode(0o644))
            .unwrap();
        std::os::unix::fs::symlink(&target, top.join(format!("link_{i}"))).unwrap();
    }
    let mut cmd = Command::new(&race_bin);
    cmd.arg("4").arg(&root).current_dir(&root).env_clear().env("LSC_TEST_SLOW_CHMOD", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "race fchmodat2 stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 8, "race fchmodat2 lines: {lines:?}");
    let link_errors = lines.iter().filter(|l| **l == "IsLinkError is a symbolic link").count();
    for line in &lines {
        assert!(
            *line == "IsLinkError is a symbolic link" || *line == "ok",
            "unexpected race fchmodat2 outcome: {line}"
        );
    }
    assert!(link_errors > 0, "expected raced symlink EOPNOTSUPP -> IsLinkError, got {lines:?}");
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o7777, 0o400);

    // 3a. Pre-6.6 fallback (LSC_TEST_NO_FCHMODAT2): symlink swapped in after precheck -> O_PATH fstat -> IsLinkError.
    let root = fresh("dir-chmod-race-opath-link");
    let top = root.join("top");
    let outside = root.join("outside");
    std::fs::create_dir(&top).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let target = outside.join("target");
    std::fs::write(&target, "keep").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o400)).unwrap();
    for i in 0..8 {
        std::fs::write(top.join(format!("sw_{i}")), "z").unwrap();
        std::fs::set_permissions(top.join(format!("sw_{i}")), std::fs::Permissions::from_mode(0o000))
            .unwrap();
        std::os::unix::fs::symlink(&target, top.join(format!("link_{i}"))).unwrap();
    }
    let mut cmd = Command::new(&race_bin);
    cmd.arg("4")
        .arg(&root)
        .current_dir(&root)
        .env_clear()
        .env("LSC_TEST_NO_FCHMODAT2", "1")
        .env("LSC_TEST_SLOW_CHMOD", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "race opath-link stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 8, "race opath-link lines: {lines:?}");
    let link_errors = lines.iter().filter(|l| **l == "IsLinkError is a symbolic link").count();
    for line in &lines {
        assert!(
            *line == "IsLinkError is a symbolic link" || *line == "ok",
            "unexpected race opath-link outcome: {line}"
        );
    }
    assert!(link_errors > 0, "expected O_PATH fstat -> IsLinkError, got {lines:?}");
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o7777, 0o400);

    // 3b. Pre-6.6 fallback (LSC_TEST_NO_FCHMODAT2): symlink swapped in after O_PATH fstat
    // -> /proc/self/fd chmods only the held mode-000 inode, never the symlink target.
    let root = fresh("dir-chmod-race-opath-held");
    let top = root.join("top");
    let outside = root.join("outside");
    std::fs::create_dir(&top).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let target = outside.join("target");
    std::fs::write(&target, "keep").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o400)).unwrap();
    for i in 0..8 {
        let orig = top.join(format!("orig_{i}"));
        std::fs::write(&orig, "z").unwrap();
        std::fs::hard_link(&orig, top.join(format!("sw_{i}"))).unwrap();
        std::fs::set_permissions(&orig, std::fs::Permissions::from_mode(0o000)).unwrap();
        std::os::unix::fs::symlink(&target, top.join(format!("link_{i}"))).unwrap();
    }
    let mut cmd = Command::new(&race_bin);
    cmd.arg("14")
        .arg(&root)
        .current_dir(&root)
        .env_clear()
        .env("LSC_TEST_NO_FCHMODAT2", "1")
        .env("LSC_TEST_SLOW_CHMOD", "1");
    let out = run_command(cmd);
    assert_eq!(out.status.code(), Some(0), "race opath-held stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 8, "race opath-held lines: {lines:?}");
    let oks = lines.iter().filter(|l| **l == "ok").count();
    for line in &lines {
        assert!(
            *line == "ok" || *line == "IsLinkError is a symbolic link",
            "unexpected race opath-held outcome: {line}"
        );
    }
    assert!(oks > 0, "expected held O_PATH /proc/self/fd chmod to succeed, got {lines:?}");
    let orig_changed = (0..8)
        .filter(|i| {
            std::fs::metadata(top.join(format!("orig_{i}"))).unwrap().permissions().mode() & 0o7777 == 0o600
        })
        .count();
    assert!(orig_changed > 0, "expected original held inode to reach 0o600");
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o7777, 0o400);
}

/// The checker enforces `d.chmod`'s wait, receiver, arity, `mode:` label,
/// literal range, type, `fs.write` requirement, `builtinWins`, user `chmod`
/// method preservation, node refusal, and cross-builds for macOS arm64 and
/// Linux arm64.
#[test]
fn the_checker_and_node_hold_dir_chmod_rules() {
    let dir = fresh("dir-chmod-rules");
    for (name, body, said) in [
        ("missing-wait", "d.chmod(\"x\", mode: 0o600)", "`chmod` waits for I/O"),
        (
            "now-receiver",
            "_ <= now d.chmod(\"x\", mode: 0o600)",
            "this method does not change its receiver; remove `now`",
        ),
        ("zero-args", "_ <= d.chmod()", "`chmod` takes `name` and `mode:`"),
        ("one-arg", "_ <= d.chmod(\"x\")", "`chmod` takes `name` and `mode:`"),
        ("three-args", "_ <= d.chmod(\"x\", mode: 0o600, 1)", "`chmod` takes `name` and `mode:`"),
        ("unlabeled", "_ <= d.chmod(\"x\", 0o600)", "`chmod` requires the `mode:` label"),
        ("bad-label", "_ <= d.chmod(\"x\", perm: 0o600)", "unexpected argument label `perm`"),
        ("neg-lit", "_ <= d.chmod(\"x\", mode: -1)", "`mode:` must be in 0..4095 (0o7777)"),
        ("big-lit", "_ <= d.chmod(\"x\", mode: 0o10000)", "`mode:` must be in 0..4095 (0o7777)"),
        ("bad-type", "_ <= d.chmod(\"x\", mode: \"600\")", "expected `int`"),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!(
            "fn main[fs]():\n  o <= fs.openDir(\".\", write: true)\n  if o is IoError: return\n  d = o\n  {body}\n"
        );
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(text(&out.stderr).contains(said), "{name}: {}", text(&out.stderr));
    }

    // User struct's own `chmod` method keeps its parameters, and a helper
    // taking `DirHandle` needs no capability list.
    let user_method = dir.join("user-chmod.lsc");
    std::fs::write(
        &user_method,
        "struct Policy:\n  tag: str\n\n  fn chmod(self, a: str, b: int, c: bool) -> str:\n    self.tag + a + b.text()\n\nfn setMode(d: DirHandle, m: int) -> null | IoError:\n  r <= d.chmod(\"x\", mode: m)\n  r\n\nfn main():\n  p = Policy(tag: \"k\")\n  _ = p.chmod(\"a\", 1, true)\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", user_method.to_str().unwrap()]);
    assert!(out.status.success(), "user chmod & helper: {}", text(&out.stderr));

    // Root module's `fn chmod(d: DirHandle)` gets `builtinWins`' error.
    let own_fn = dir.join("own-fn-chmod.lsc");
    std::fs::write(
        &own_fn,
        "fn chmod(d: DirHandle, name: str) -> int:\n  0\n\nfn main[fs]():\n  d <= fs.openDir(\".\", write: true)\n  if d is DirHandle:\n    _ <= d.chmod(\"x\", mode: 0o600)\n    now d.close()\n",
    )
    .unwrap();
    let out = lsc(&["check", "--dev", own_fn.to_str().unwrap()]);
    assert!(!out.status.success(), "own fn chmod(d: DirHandle) passed");
    assert!(
        text(&out.stderr).contains("is `DirHandle`'s built-in method `chmod`, not your function `chmod`"),
        "{}",
        text(&out.stderr)
    );

    // Node target refuses `d.chmod` at compile time.
    let node_src = dir.join("node-chmod.lsc");
    std::fs::write(
        &node_src,
        "fn setMode(d: DirHandle) -> null | IoError:\n  r <= d.chmod(\"x\", mode: 0o600)\n  r\n\nfn main():\n  pass\n",
    )
    .unwrap();
    let node_out = dir.join("node-chmod.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        node_src.to_str().unwrap(),
        "-o",
        node_out.to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "d.chmod built for node");
    assert!(
        text(&out.stderr)
            .contains("`d.chmod` is native only: node has no openat call, so it has no `DirHandle`"),
        "{}",
        text(&out.stderr)
    );
    assert!(!node_out.exists(), "node build wrote a script");

    // Cross-build for Apple Silicon macOS and Linux arm64.
    let cross_src = dir.join("cross-chmod.lsc");
    std::fs::write(
        &cross_src,
        "fn main[fs]():\n  d <= fs.openDir(\".\", write: true)\n  if d is IoError: return\n  _ <= d.chmod(\"a\", mode: 0o700)\n  now d.close()\n",
    )
    .unwrap();
    for target in ["arm64-macos", "arm64-linux"] {
        let bin = dir.join(format!("cross-{target}"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            target,
            cross_src.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "cross-build {target}: {}", text(&out.stderr));
    }
}

/// `d.rename(from, to, toDir: dst[, noReplace: b])` renames entries between
/// two distinct held `DirHandle`s (and when `toDir: d` is the same handle),
/// supporting both replacing and atomic `noReplace: true`, enforcing open and
/// writable checks on BOTH handles, validating single names on both sides, and
/// preserving source-missing precedence on macOS. Native only.
#[test]
fn a_dir_handle_renames_across_held_directories() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  src <= fs.openDir(root + \"/src\", write: true)
  if src is IoError:
    print(\"open src: \" + src.message)
    return
  dst <= fs.openDir(root + \"/dst\", write: true)
  if dst is IoError:
    print(\"open dst: \" + dst.message)
    return
  r1 <= src.rename(\"f1\", \"moved1\", toDir: dst)
  print(\"move absent: \" + said(r1))
  r2 <= src.rename(\"f2\", \"existing\", toDir: dst)
  print(\"replace default: \" + said(r2))
  r3 <= src.rename(\"f3\", \"existing-false\", toDir: dst, noReplace: false)
  print(\"replace false: \" + said(r3))
  r4 <= src.rename(\"f4\", \"fresh-nr\", toDir: dst, noReplace: true)
  print(\"noReplace absent: \" + said(r4))
  r5 <= src.rename(\"keep\", \"occupied-file\", toDir: dst, noReplace: true)
  print(\"noReplace file: \" + said(r5))
  r6 <= src.rename(\"keep\", \"occupied-dir\", toDir: dst, noReplace: true)
  print(\"noReplace dir: \" + said(r6))
  r7 <= src.rename(\"keep\", \"occupied-link\", toDir: dst, noReplace: true)
  print(\"noReplace link: \" + said(r7))
  r8 <= src.rename(\"keep\", \"occupied-dangling\", toDir: dst, noReplace: true)
  print(\"noReplace dangling: \" + said(r8))
  r9 <= src.rename(\"missing\", \"occupied-file\", toDir: dst, noReplace: true)
  print(\"noReplace missing src: \" + said(r9))
  r10 <= src.rename(\"subdir\", \"moved-dir\", toDir: dst, noReplace: true)
  print(\"move dir: \" + said(r10))
  r11 <= src.rename(\"slink\", \"moved-link\", toDir: dst, noReplace: true)
  print(\"move symlink: \" + said(r11))
  r12 <= src.rename(\"same-a\", \"same-b\", toDir: src, noReplace: true)
  print(\"same handle: \" + said(r12))
  r13 <= src.rename(\"a/b\", \"ok\", toDir: dst)
  print(\"bad from: \" + said(r13))
  r14 <= src.rename(\"keep\", \"a/b\", toDir: dst)
  print(\"bad to: \" + said(r14))
  ro_src <= fs.openDir(root + \"/src\", write: false)
  ro_dst <= fs.openDir(root + \"/dst\", write: false)
  if ro_src is DirHandle and ro_dst is DirHandle:
    q1 <= ro_src.rename(\"keep\", \"x\", toDir: dst)
    print(\"ro src: \" + said(q1))
    q2 <= src.rename(\"keep\", \"x\", toDir: ro_dst)
    print(\"ro dst: \" + said(q2))
    now ro_src.close()
    now ro_dst.close()
  c_src <= fs.openDir(root + \"/src\", write: true)
  c_dst <= fs.openDir(root + \"/dst\", write: true)
  if c_src is DirHandle and c_dst is DirHandle:
    now c_src.close()
    q3 <= c_src.rename(\"keep\", \"x\", toDir: dst)
    print(\"closed src: \" + said(q3))
    now c_dst.close()
    q4 <= src.rename(\"keep\", \"x\", toDir: c_dst)
    print(\"closed dst: \" + said(q4))
  now src.close()
  now dst.close()
"
    );
    same(
        "dir-rename-cross-dir",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            let src = root.join("src");
            let dst = root.join("dst");
            std::fs::create_dir(&src).unwrap();
            std::fs::create_dir(&dst).unwrap();
            std::fs::write(src.join("f1"), "one").unwrap();
            std::fs::write(src.join("f2"), "two-new").unwrap();
            std::fs::write(src.join("f3"), "three-new").unwrap();
            std::fs::write(src.join("f4"), "four").unwrap();
            std::fs::write(src.join("keep"), "keep-src").unwrap();
            std::fs::write(src.join("same-a"), "same").unwrap();
            std::fs::create_dir(src.join("subdir")).unwrap();
            std::fs::write(src.join("subdir").join("inner"), "inside").unwrap();
            std::os::unix::fs::symlink("keep", src.join("slink")).unwrap();

            std::fs::write(dst.join("existing"), "two-old").unwrap();
            std::fs::write(dst.join("existing-false"), "three-old").unwrap();
            std::fs::write(dst.join("occupied-file"), "stay-file").unwrap();
            std::fs::create_dir(dst.join("occupied-dir")).unwrap();
            std::os::unix::fs::symlink("occupied-file", dst.join("occupied-link")).unwrap();
            std::os::unix::fs::symlink("nowhere", dst.join("occupied-dangling")).unwrap();
        },
        |_| {
            "move absent: ok\n\
replace default: ok\n\
replace false: ok\n\
noReplace absent: ok\n\
noReplace file: ExistsError already exists\n\
noReplace dir: ExistsError already exists\n\
noReplace link: ExistsError already exists\n\
noReplace dangling: ExistsError already exists\n\
noReplace missing src: NotFoundError not found\n\
move dir: ok\n\
move symlink: ok\n\
same handle: ok\n\
bad from: InvalidError not a single name\n\
bad to: InvalidError not a single name\n\
ro src: InvalidError the directory handle is read-only\n\
ro dst: InvalidError the directory handle is read-only\n\
closed src: ClosedError the directory handle is closed\n\
closed dst: ClosedError the directory handle is closed\n"
                .to_string()
        },
        |root, _| {
            let src = root.join("src");
            let dst = root.join("dst");
            assert!(!src.join("f1").exists());
            assert_eq!(std::fs::read_to_string(dst.join("moved1")).unwrap(), "one");
            assert_eq!(std::fs::read_to_string(dst.join("existing")).unwrap(), "two-new");
            assert_eq!(std::fs::read_to_string(dst.join("existing-false")).unwrap(), "three-new");
            assert_eq!(std::fs::read_to_string(dst.join("fresh-nr")).unwrap(), "four");
            assert_eq!(std::fs::read_to_string(src.join("keep")).unwrap(), "keep-src");
            assert_eq!(std::fs::read_to_string(dst.join("occupied-file")).unwrap(), "stay-file");
            assert!(dst.join("occupied-dir").is_dir());
            assert!(std::fs::symlink_metadata(dst.join("occupied-link")).unwrap().file_type().is_symlink());
            assert!(
                std::fs::symlink_metadata(dst.join("occupied-dangling")).unwrap().file_type().is_symlink()
            );
            assert_eq!(std::fs::read_to_string(dst.join("moved-dir").join("inner")).unwrap(), "inside");
            assert!(std::fs::symlink_metadata(dst.join("moved-link")).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_link(dst.join("moved-link")).unwrap(), std::path::Path::new("keep"));
            assert!(!src.join("same-a").exists());
            assert_eq!(std::fs::read_to_string(src.join("same-b")).unwrap(), "same");
        },
    );
}

/// Renaming BOTH the source and destination directories after `fs.openDir` and
/// placing decoys at both original paths never redirects cross-dir `d.rename`.
#[test]
fn a_dir_handle_cross_dir_rename_tracks_moved_parents() {
    let source = format!(
        "{NAME_HELPERS}fn main[fs, args, log]():
  root = rootOf()
  src <= fs.openDir(root + \"/src\", write: true)
  dst <= fs.openDir(root + \"/dst\", write: true)
  if src is IoError or dst is IoError:
    print(\"open failed\")
    return
  _ <= fs.rename(root + \"/src\", root + \"/src-moved\")
  _ <= fs.rename(root + \"/dst\", root + \"/dst-moved\")
  _ <= fs.makeDir(root + \"/src\", mode: 0o755)
  _ <= fs.makeDir(root + \"/dst\", mode: 0o755)
  _ <= fs.writeText(root + \"/src/item\", \"decoy-src\")
  _ <= fs.writeText(root + \"/dst/moved\", \"decoy-dst\")
  r <= src.rename(\"item\", \"moved\", toDir: dst, noReplace: true)
  print(\"cross rename: \" + said(r))
  now src.close()
  now dst.close()
"
    );
    same(
        "dir-rename-cross-moved",
        &source,
        &[Mode::Native],
        0o022,
        |root| {
            std::fs::create_dir(root.join("src")).unwrap();
            std::fs::create_dir(root.join("dst")).unwrap();
            std::fs::write(root.join("src").join("item"), "real-src").unwrap();
        },
        |_| "cross rename: ok\n".to_string(),
        |root, _| {
            assert!(!root.join("src-moved").join("item").exists());
            assert_eq!(std::fs::read_to_string(root.join("dst-moved").join("moved")).unwrap(), "real-src");
            assert_eq!(std::fs::read_to_string(root.join("src").join("item")).unwrap(), "decoy-src");
            assert_eq!(std::fs::read_to_string(root.join("dst").join("moved")).unwrap(), "decoy-dst");
        },
    );
}

/// Cross-held-directory `d.rename(..., toDir: dst)` uncertain contract on
/// Linux: EIO and EINTR from `renameat2` are `UncertainError` (never retried),
/// EXDEV is `CrossDeviceError`, `noReplace: true` maps ENOTSUP/ENOSYS/EINVAL
/// to `UnsupportedError`, and other errnos are definite.
#[cfg(target_os = "linux")]
#[test]
fn cross_dir_rename_is_uncertain_only_on_eio_and_eintr() {
    let source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  src <= fs.openDir(rootOf() + \"/src\", write: true)
  dst <= fs.openDir(rootOf() + \"/dst\", write: true)
  if src is IoError or dst is IoError:
    print(\"open failed\")
    return
  r <= src.rename(\"a\", \"b\", toDir: dst)
  print(\"rename: \" + said(r))
  now src.close()
  now dst.close()
"
    );
    let binary = build_native("cross-rename-uncertain", &source);
    let cases: [(&str, u32, &str); 7] = [
        ("EIO", 5, "rename: UncertainError uncertain: input/output error (EIO)\n"),
        ("EINTR", 4, "rename: UncertainError uncertain: interrupted system call (EINTR)\n"),
        ("EXDEV", 18, "rename: CrossDeviceError on another file system\n"),
        ("EACCES", 13, "rename: PermissionError permission denied\n"),
        ("EPERM", 1, "rename: PermissionError permission denied\n"),
        ("EROFS", 30, "rename: OtherIoError I/O failed: read-only file system (EROFS)\n"),
        ("ENOSPC", 28, "rename: OtherIoError I/O failed: no space left on device (ENOSPC)\n"),
    ];
    for (name, errno, expected) in cases {
        let root = fresh("cross-rename-uncertain-case");
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("dst")).unwrap();
        std::fs::write(root.join("src").join("a"), "payload").unwrap();
        let mut command = Command::new(&binary);
        command.arg(&root).current_dir(&root).env_clear();
        let out = run_command(refusing(command, rename_call(), errno));
        assert_eq!(text(&out.stdout), expected, "{name}: stderr: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{name}: exit status");
        assert!(root.join("src").join("a").exists(), "{name}: src/a untouched");
        assert!(!root.join("dst").join("b").exists(), "{name}: dst/b absent");
    }

    let nr_source = format!(
        "{HELPERS}{NAME_HELPERS}fn main[fs, args, log]():
  src <= fs.openDir(rootOf() + \"/src\", write: true)
  dst <= fs.openDir(rootOf() + \"/dst\", write: true)
  if src is IoError or dst is IoError:
    print(\"open failed\")
    return
  r <= src.rename(\"a\", \"b\", toDir: dst, noReplace: true)
  print(\"nr: \" + said(r))
  now src.close()
  now dst.close()
"
    );
    let nr_binary = build_native("cross-rename-nr-unsupported", &nr_source);
    for (name, errno) in [("EOPNOTSUPP", 95), ("ENOSYS", 38), ("EINVAL", 22)] {
        let root = fresh("cross-rename-nr-case");
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("dst")).unwrap();
        std::fs::write(root.join("src").join("a"), "payload").unwrap();
        let mut command = Command::new(&nr_binary);
        command.arg(&root).current_dir(&root).env_clear();
        let out = run_command(refusing(command, rename_call(), errno));
        assert_eq!(
            text(&out.stdout),
            "nr: UnsupportedError not supported by the file system\n",
            "{name}: stderr: {}",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{name}: exit status");
        assert!(root.join("src").join("a").exists());
        assert!(!root.join("dst").join("b").exists());
    }
}

/// The checker enforces `d.rename(..., toDir: dst[, noReplace: b])` arity,
/// label order, duplicate/null checks, types, `--target node` compile-time
/// refusal, and cross-builds for macOS arm64 and Linux arm64.
#[test]
fn the_checker_and_node_hold_cross_dir_rename_rules() {
    let dir = fresh("dir-cross-rename-rules");
    for (name, body, said) in [
        ("missing-wait", "src.rename(\"a\", \"b\", toDir: dst)", "`rename` waits for I/O"),
        (
            "now-receiver",
            "_ <= now src.rename(\"a\", \"b\", toDir: dst)",
            "this method does not change its receiver; remove `now`",
        ),
        (
            "too-many",
            "_ <= src.rename(\"a\", \"b\", toDir: dst, noReplace: true, 1)",
            "`rename` takes `from`, `to`, then optional `toDir:` and `noReplace:`",
        ),
        (
            "swapped-order",
            "_ <= src.rename(\"a\", \"b\", noReplace: true, toDir: dst)",
            "`toDir:` must come before `noReplace:`",
        ),
        ("dup-todir", "_ <= src.rename(\"a\", \"b\", toDir: dst, toDir: dst)", "`toDir:` is given twice"),
        (
            "dup-noreplace",
            "_ <= src.rename(\"a\", \"b\", noReplace: true, noReplace: false)",
            "`noReplace:` is given twice",
        ),
        (
            "unlabeled-4",
            "_ <= src.rename(\"a\", \"b\", dst, true)",
            "`rename` requires the `toDir:` and `noReplace:` labels",
        ),
        (
            "null-todir-3",
            "_ <= src.rename(\"a\", \"b\", toDir: null)",
            "`toDir:` takes a `DirHandle`, not `null`",
        ),
        (
            "null-todir-4",
            "_ <= src.rename(\"a\", \"b\", toDir: null, noReplace: true)",
            "`toDir:` takes a `DirHandle`, not `null`",
        ),
        ("bad-todir-type", "_ <= src.rename(\"a\", \"b\", toDir: \"dst\")", "expected `DirHandle`"),
        ("bad-nr-type", "_ <= src.rename(\"a\", \"b\", toDir: dst, noReplace: 1)", "expected `bool`"),
        (
            "bad-label",
            "_ <= src.rename(\"a\", \"b\", targetDir: dst)",
            "unexpected argument label `targetDir`",
        ),
    ] {
        let src = dir.join(format!("{name}.lsc"));
        let source = format!("fn move(src: DirHandle, dst: DirHandle):\n  {body}\nfn main(): pass\n");
        std::fs::write(&src, &source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{name}: lsc check passed:\n{source}");
        assert!(text(&out.stderr).contains(said), "{name}: {}", text(&out.stderr));
    }

    // Valid forms check cleanly natively and are refused on `--target node`.
    for (name, call) in [
        ("todir", "_ <= src.rename(\"a\", \"b\", toDir: dst)"),
        ("todir-nr", "_ <= src.rename(\"a\", \"b\", toDir: dst, noReplace: true)"),
        ("todir-dyn", "_ <= src.rename(\"a\", \"b\", toDir: dst, noReplace: flag)"),
        ("todir-task", "t = task src.rename(\"a\", \"b\", toDir: dst, noReplace: flag)\n  _ <= t"),
    ] {
        let src = dir.join(format!("node-{name}.lsc"));
        let caps = if name == "todir-task" { "[task]" } else { "" };
        let source = format!(
            "fn move{caps}(src: DirHandle, dst: DirHandle, flag: bool):\n  {call}\nfn main(): pass\n"
        );
        std::fs::write(&src, &source).unwrap();
        let check = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(check.status.success(), "{name}: native check: {}", text(&check.stderr));
        let script = dir.join(format!("node-{name}.mjs"));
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
        assert!(!out.status.success(), "{name}: cross-dir rename built for node");
        let expected = if name == "todir-task" {
            "`task` on method `DirHandle.rename`: not yet on the node target"
        } else {
            "`d.rename` is native only: node has no openat call"
        };
        assert!(text(&out.stderr).contains(expected), "{name}: {}", text(&out.stderr));
        assert!(!script.exists(), "{name}: node build wrote a script");
    }

    // Cross-build for Apple Silicon macOS and Linux arm64.
    let cross_src = dir.join("cross-rename-todir.lsc");
    std::fs::write(
        &cross_src,
        "fn main[fs]():\n  a <= fs.openDir(\".\", write: true)\n  b <= fs.openDir(\".\", write: true)\n  if a is DirHandle and b is DirHandle:\n    _ <= a.rename(\"x\", \"y\", toDir: b)\n    _ <= a.rename(\"x\", \"y\", toDir: b, noReplace: true)\n    now a.close()\n    now b.close()\n",
    )
    .unwrap();
    for target in ["arm64-macos", "arm64-linux"] {
        let bin = dir.join(format!("cross-{target}"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            target,
            cross_src.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "cross-build {target}: {}", text(&out.stderr));
    }
}
