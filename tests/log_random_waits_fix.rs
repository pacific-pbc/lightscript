//! `lsc migrate`'s `log-random-waits` (L3.2, src/fix/io_waits.rs): log
//! writes and random draws wait and give `IoError`.
//! 1. A `log.out(x)` statement takes its wait and drops the write's error
//!    on purpose, as the program did: `_ <= log.out(x)`. With
//!    `--bubble-errors`, `<= log.out(x)!` where the function returns
//!    `IoError`. A write that is its function's value still gives `null`:
//!    `if log.out(x).await is IoError: null else: null`.
//! 2. A random draw in a function that returns `IoError` passes a failed
//!    draw up: `x <= random.int(1, 6)!`, or `random.hex(bytes: n).await!`.
//!    Any other draw keeps its error, which says what to write.
//!
//! Each fixed program runs natively and, where node is on PATH, on node, and
//! the two print the same.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("log_random_waits_fix").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    // Its own project: the repository's lightscript.migrated is not its.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// A program written before L3.2: its log writes and draws take no wait.
const PROGRAM: &str = "\
fn roll[random]() -> int | IoError:
  n = random.int(1, 6)
  n

fn hexOf[random](size: int in 1..8) -> str | IoError:
  random.hex(bytes: size)

fn report[log](n: int) -> null | IoError:
  log.out(n)
  if n > 6: log.err(\"too big\")
  null

fn note[log](text: str):
  log.err(text)

fn main[log, random]():
  r <= roll()
  h <= hexOf(4)
  if r is int and h is str:
    log.out(r >= 1 and r <= 6)
    log.out(h.length())
  _ <= report(3)
  await note(\"done\")
";

#[test]
fn the_check_says_what_to_write() {
    let dir = workspace("check", &[("main.lsc", PROGRAM)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert_eq!(check.status.code(), Some(1), "{}", text(&check.stderr));
    let said = text(&check.stderr);
    for line in [
        "error: `random.int` waits for I/O; write `x <= random.int(...)`",
        "help: the function returns `IoError`, so `!` passes a failed draw up, as in `x <= random.int(1, 6)!` or `random.bytes(n).await!`",
        "error: `log.out` waits for I/O; write `log(...)`, a plain log line",
        "help: write `log(n)`, a plain log line that never waits, or `await log.out(n)!` to pass a failed write up",
    ] {
        assert!(said.contains(line), "missing {line:?} in:\n{said}");
    }
}

/// The record of a project that has had every earlier migration,
/// `must-handle-drops` with them, as each project that migrated before
/// L3.2 has: only `log-random-waits` runs.
const RECORDED: &str = "lsc = \"lsc-47decb3c\"\ndone = [\n  \"new-methods-plain-call\",\n  \"wait-on-error\",\n  \"import-unalias\",\n  \"json-error-path\",\n  \"negative-from\",\n  \"task-groups\",\n  \"loops-go-on\",\n  \"must-handle-drops\",\n  \"builtin-methods-win\",\n]\n";

/// Nor is a write's wait that the program already had on that line: only
/// the waits `log-random-waits` wrote (a review of the fix above, which
/// took any `<= log.err(` on the line for one).
#[test]
fn a_wait_the_program_wrote_on_a_write_line_keeps_its_error() {
    let source = "fn save[log](flag: bool) -> null | IoError:\n  if flag: log.out(\"x\") else: <= log.err(\"y\")\n  null\n\nfn main[log]():\n  r <= save(true)\n  if r is IoError: _ <= log.err(r.message)\n";
    let dir = workspace("own-wait", &[("main.lsc", source), ("lightscript.migrated", RECORDED)]);
    let migrated = lsc(&dir, &["migrate", "main.lsc"]);
    let said = text(&migrated.stderr);
    let after = read(&dir, "main.lsc");
    assert!(
        after.contains("else: <= log.err(\"y\")") && !after.contains("_ <= log.err(\"y\")"),
        "the program's own `<= log.err(\"y\")` was rewritten:\n{after}\n{said}"
    );
    assert!(!migrated.status.success(), "{said}");
}
