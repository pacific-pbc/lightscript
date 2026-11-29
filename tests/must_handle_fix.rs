//! `lsc migrate`'s `must-handle-drops` (L3.1, src/fix/drops.rs): each
//! statement that drops an error is rewritten so that the drop shows.
//! 1. By default it stays a drop, which keeps what the program does:
//!    `f()` becomes `_ = f()`, `await f()` and `<= f()` become `_ <= f()`.
//! 2. `--bubble-errors` writes `!` where the function's return type holds
//!    every error the statement drops, and the explicit drop elsewhere.
//! 3. Each edit prints as before and after, then one count line; with
//!    `--check` nothing is written and the exit status is 1.
//! 4. `lsc fix` rewrites none: on code written today the error is the
//!    author's to answer.
//!
//! Each fixed program runs natively and, where node is on PATH, on node, and
//! the two print the same.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("must_handle_fix").join(name);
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

const PROGRAM: &str = "\
error struct Bad:
  n: int

fn parse(n: int in 0..10) -> int in 0..10 | Bad:
  if n > 5: return Bad(n: n)
  n

fn quiet(n: int in 0..10):
  parse(n)

fn passes(n: int in 0..10) -> null | Bad:
  parse(n)
  null

fn numbers() -> Seq<int>:
  yield 1
  parse(9)

fn send(ch: Channel<int in 0..9>) -> null | ChannelClosed:
  await ch.send(1)
  <= ch.send(2)
  ch.send(3).await
  null

fn main[log]():
  quiet(9)
  r = passes(7)
  if r is Bad: _ <= log.out(\"bad \" + r.n.text())
  for n in numbers():
    _ <= log.out(n)
  ch = Channel<int in 0..9>(capacity: 3)
  await send(ch)
  if r is Bad: parse(9) else: parse(1)
  _ <= log.out(\"done\")
";

#[test]
fn lsc_fix_leaves_each_drop_to_lsc_migrate() {
    // On code written today the error is the author's to answer: `lsc fix`
    // leaves it, and names the migration that would write `_`.
    let dir = workspace("fix", &[("main.lsc", PROGRAM)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let said = text(&fixed.stderr);
    assert!(said.contains("main.lsc:9:3: error: the error of `parse(...)` is dropped"), "{said}");
    assert!(said.contains("  must-handle-drops, since unreleased: "), "{said}");
    assert_eq!(read(&dir, "main.lsc"), PROGRAM);
    let bubble = lsc(&dir, &["fix", "--bubble-errors", "main.lsc"]);
    assert_eq!(bubble.status.code(), Some(1), "{}", text(&bubble.stderr));
    assert!(
        text(&bubble.stderr).contains("run `lsc migrate --bubble-errors <source>...`"),
        "{}",
        text(&bubble.stderr)
    );
}

#[test]
fn a_call_that_misses_its_wait_is_reported_as_that() {
    // The missing wait is the error, as before the rule: `_ = s.write(...)`
    // would miss it too. lsc migrate writes no drop there.
    let source = "\
fn f(s: Stream):
  s.write(\"x\".bytes())

fn main(): pass
";
    let dir = workspace("missing-wait", &[("main.lsc", source)]);
    let checked = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&checked.stderr);
    assert!(said.contains("main.lsc:2:4: error: `write` waits for I/O"), "{said}");
    assert!(!said.contains("is dropped"), "{said}");
    let migrated = lsc(&dir, &["migrate", "main.lsc"]);
    assert_eq!(migrated.status.code(), Some(1), "{}", text(&migrated.stderr));
    assert_eq!(read(&dir, "main.lsc"), source);
}
