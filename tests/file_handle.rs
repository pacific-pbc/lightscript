//! The file handle (docs/file-handle.md): `fs.open`, a `FileHandle`'s
//! methods and `fs.syncDir` on `--target node`, plain, under
//! `tests/golden_node.rs`'s poisoned prelude, and under node's permission
//! model, and natively on Linux and Apple Silicon macOS, each in a fresh
//! tree under this test's own temporary directory, with a set umask. Each
//! expected output is written out here, the same on every target but where
//! the document says they differ.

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
#[cfg(target_os = "linux")]
use seccomp_filter::{closes_fail, under_filter};

use std::os::unix::fs::{FileTypeExt, PermissionsExt};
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
link from outside in, followed reads: 696e\nmissing inside: not found\ncreate inside: ok\n\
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
/// the check and the open never leads out ("Opening", item 3.3). A thread swaps `jail/d` between a directory and
/// a link to `../outside`, while the program opens `jail/d/f` again and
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
/// `fs.write`'s, and the two checks must name one file (a review finding). The narrowings here are disjoint, `r` and
/// `w`, so no open may succeed. A thread swaps the link `l` between `r/d`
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
  if r is NotEmptyError: return \"NotEmptyError\"
  if r is ExistsError: return \"ExistsError\"
  if r is CrossDeviceError: return \"CrossDeviceError\"
  if r is InvalidError: return \"InvalidError\"
  if r is ClosedError: return \"ClosedError\"
  if r is InvalidDataError: return \"InvalidDataError\"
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

/// A `FileHandle`'s `flock`, `unflock` and `info` are new since lsc-89a37e35,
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
    for name in ["flock", "unflock", "info"] {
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
