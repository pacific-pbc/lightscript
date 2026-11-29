//! `args.executable()` of a program whose file was replaced or removed
//! while it ran. Linux's /proc/self/exe then reads "<path> (deleted)";
//! the runtime gives <path>, without the suffix, so a program that runs
//! itself again (an updater, an autoroll) starts the new file
//! at that path, rather than nothing (runtime/io.lsc, `executableCall`).
//!
//! 1. A new binary renamed over the path (an atomic replace) while the
//!    program waits: its path, the same as before the rename.
//! 2. The file removed while the program waits: its path still.
//!
//! A start from an image (a memfd) is tests/proc_start_image.rs's.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Write};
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
        .join("args_executable_replaced")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The program: says its path, waits for a line on standard input, then
/// says its path again.
const WAITER: &str = r#"
fn main[args, stdio, log]() -> null | IoError:
  _ <= log.out(f'before ${args.executable() ?: "none"}')
  for line in stdio.input.reader().lines():
    _ <= log.out(f'after ${line!} ${args.executable() ?: "none"}')
    return null
  null
"#;

/// `WAITER` built in `dir` as `name`, with a cache of its own.
fn build(dir: &Path, name: &str) -> PathBuf {
    std::fs::write(dir.join("waiter.lsc"), WAITER).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "waiter.lsc", "-o", name])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(out.status.success(), "lsc build: {}", text(&out.stderr));
    dir.join(name)
}

/// Starts `program`, reads its first line, runs `change`, checks that the
/// kernel now names its file deleted, then lets it go on: its two lines.
fn around(program: &Path, change: impl FnOnce()) -> (String, String) {
    let mut child = Command::new(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut before = String::new();
    out.read_line(&mut before).unwrap();
    change();
    let link = std::fs::read_link(format!("/proc/{}/exe", child.id())).unwrap();
    assert!(link.to_string_lossy().ends_with(" (deleted)"), "not replaced: {}", link.display());
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"go\n").unwrap();
    drop(stdin);
    let mut after = String::new();
    out.read_line(&mut after).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "the program failed: {before}{after}");
    (before, after)
}

#[test]
fn a_binary_renamed_over_its_path_gives_that_path() {
    let dir = fresh("renamed");
    let program = build(&dir, "prog");
    // A copy is a file of its own (a second build could link the cache's).
    let next = dir.join("prog.next");
    std::fs::copy(&program, &next).unwrap();
    let (before, after) = around(&program, || std::fs::rename(&next, &program).unwrap());
    assert_eq!(before, format!("before {}\n", program.display()));
    assert_eq!(after, format!("after go {}\n", program.display()), "after the rename");
}

#[test]
fn a_removed_binary_gives_the_path_it_ran_from() {
    let dir = fresh("removed");
    let program = build(&dir, "prog");
    let (before, after) = around(&program, || std::fs::remove_file(&program).unwrap());
    assert_eq!(before, format!("before {}\n", program.display()));
    assert_eq!(after, format!("after go {}\n", program.display()), "after the remove");
}
