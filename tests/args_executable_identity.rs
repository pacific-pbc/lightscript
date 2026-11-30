//! `args.executableIdentity()`: the `FileInfo` of the file the running
//! program was loaded from, whose `device` and `inode` stay the running
//! file's after another file is renamed over its path, while
//! `fs.info(path)` then gives the new file's (runtime/io.lsc,
//! `executableIdentityCall`).
//!
//! 1. Another binary renamed over the path while the program waits: its
//!    identity is the file's from before the rename, and no longer the
//!    path's.
//! 2. The file removed while the program waits (Linux): its identity is
//!    still the removed file's, and the path has none.
//! 3. A /proc that is no procfs: null, never a stat of /proc/self/exe.
//!    The runtime's test hook (runtime/io.lsc, `heldTestMissing`), only in
//!    a build with the test-only `--test-clock-hook`, reads /proc's file
//!    system type as 0 when LSC_TEST_ATTACH_MISSING holds 8.
//!
//! runtime/tests/executable_identity.test.lsc checks the rename on every
//! native target, macOS too.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("args_executable_identity")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The program: says its identity and the identity of the file at the
/// path it is given, each "<device> <inode>" or "none", waits for a line
/// on standard input, then says both again.
const WAITER: &str = r#"
fn ids[args, fs](label: str, path: str) -> str:
  let image = "none"
  got = args.executableIdentity()
  if got is FileInfo: now image = f'${got.device} ${got.inode}'
  let at = "none"
  st <= fs.info(path, follow: true)
  if st is FileInfo: now at = f'${st.device} ${st.inode}'
  f'${label} ${image} / ${at}'

fn main[args, fs, stdio, log]() -> null | IoError:
  path = args.list().get(0) ?: "none"
  first <= ids[args, fs]("before", path)
  _ <= log.out(first)
  for line in stdio.input.reader().lines():
    again <= ids[args, fs](line!, path)
    _ <= log.out(again)
    return null
  null
"#;

/// `WAITER` built in `dir` as `name`, with a cache of its own.
fn build(dir: &Path, name: &str) -> PathBuf {
    build_with(dir, name, &[])
}

/// `WAITER` built in `dir` as `name` with `extra` flags before the source.
fn build_with(dir: &Path, name: &str, extra: &[&str]) -> PathBuf {
    std::fs::write(dir.join("waiter.lsc"), WAITER).unwrap();
    let mut args = vec!["build"];
    args.extend_from_slice(extra);
    args.extend(["waiter.lsc", "-o", name]);
    let out = Command::new(lsc_test_compiler::path())
        .args(&args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "lsc build: {}", text(&out.stderr));
    dir.join(name)
}

/// "<device> <inode>" of the file at `path`.
fn id_of(path: &Path) -> String {
    let m = std::fs::metadata(path).unwrap();
    format!("{} {}", m.dev(), m.ino())
}

/// Starts `program` with its own path, reads its first line, runs
/// `change`, then lets it go on: its two lines.
fn around(program: &Path, change: impl FnOnce()) -> (String, String) {
    let mut child = Command::new(program)
        .arg(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut before = String::new();
    out.read_line(&mut before).unwrap();
    change();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"after\n").unwrap();
    drop(stdin);
    let mut after = String::new();
    out.read_line(&mut after).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "the program failed: {before}{after}");
    (before, after)
}

#[test]
fn another_binary_renamed_over_the_path_keeps_the_running_files_identity() {
    let dir = fresh("renamed");
    let program = build(&dir, "prog");
    // Another file: a copy has an inode of its own.
    let next = dir.join("prog.next");
    std::fs::copy(&program, &next).unwrap();
    let old = id_of(&program);
    let new = id_of(&next);
    assert_ne!(old, new, "the copy is a file of its own");
    let (before, after) = around(&program, || std::fs::rename(&next, &program).unwrap());
    assert_eq!(id_of(&program), new, "the rename put the new file at the path");
    assert_eq!(before, format!("before {old} / {old}\n"), "before the rename: the same file");
    assert_eq!(after, format!("after {old} / {new}\n"), "after the rename: the old file runs");
}

#[test]
fn a_removed_binary_keeps_its_identity() {
    let dir = fresh("removed");
    let program = build(&dir, "prog");
    let old = id_of(&program);
    let (before, after) = around(&program, || std::fs::remove_file(&program).unwrap());
    assert_eq!(before, format!("before {old} / {old}\n"));
    assert_eq!(after, format!("after {old} / none\n"), "after the remove");
}

#[test]
fn a_proc_that_is_no_procfs_gives_null() {
    let dir = fresh("no-procfs");
    let program = build_with(&dir, "prog", &["--dev", "--test-clock-hook"]);
    let own = id_of(&program);
    let run = |missing: Option<&str>| -> String {
        let mut command = Command::new(&program);
        command.arg(&program).stdin(Stdio::null());
        if let Some(digits) = missing {
            command.env("LSC_TEST_ATTACH_MISSING", digits);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{missing:?}: {}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout)
    };
    // The same build answers while /proc is a procfs.
    assert_eq!(run(None), format!("before {own} / {own}\n"), "with procfs");
    // Digit 8 makes /proc no procfs: null, while the path still has a file.
    assert_eq!(run(Some("8")), format!("before none / {own}\n"), "with no procfs");
}
