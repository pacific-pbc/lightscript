//! `lsc fix`'s `position-null` rule (compiler/lsc2/fix_position_null.lsc): a position from
//! `indexOf` or `lastIndexOf` compared with -1 takes the `null` test its error's help names,
//! written in the comparison's place, where the help names the comparison as the source spells it
//! and that text stands once on its line. Each other shape keeps its error, its file unchanged.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("position-null")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// Each shape the rule writes: `lsc fix` names the rule and writes exactly
/// the help's text in the comparison's place, a trailing comment untouched.
#[test]
fn lsc_fix_writes_the_null_test_the_help_names() {
    let cases = [
        (
            "bound",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: print(\"none\")\n",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i is null: print(\"none\")\n",
        ),
        (
            "bound-present",
            "fn main():\n  s = \"k:v\"\n  i = s.indexOf(\":\")\n  if i != -1: print(\"has\")\n",
            "fn main():\n  s = \"k:v\"\n  i = s.indexOf(\":\")\n  if i is int: print(\"has\")\n",
        ),
        (
            "call",
            "fn main():\n  s = \"k:v\"\n  if s.indexOf(\":\") != -1: print(\"has\")\n",
            "fn main():\n  s = \"k:v\"\n  if s.contains(\":\"): print(\"has\")\n",
        ),
        (
            "call-absent",
            "fn main():\n  s = \"abc\"\n  if s.indexOf(\":\") == -1: print(\"none\")\n",
            "fn main():\n  s = \"abc\"\n  if not s.contains(\":\"): print(\"none\")\n",
        ),
        (
            "last",
            "fn main():\n  name = \"readme\"\n  dot = name.lastIndexOf(\".\")\n  if dot == -1: print(\"no extension\")\n",
            "fn main():\n  name = \"readme\"\n  dot = name.lastIndexOf(\".\")\n  if dot is null: print(\"no extension\")\n",
        ),
        (
            "bracket-text",
            "fn main():\n  s = \"a)b\"\n  ok = (s.indexOf(\")\") == -1)\n  print(ok)\n",
            "fn main():\n  s = \"a)b\"\n  ok = (not s.contains(\")\"))\n  print(ok)\n",
        ),
        (
            "fstring-quote",
            "fn main():\n  s = \"do\"\n  ok = (s.indexOf(f'don\\'t') == -1)\n  print(ok)\n",
            "fn main():\n  s = \"do\"\n  ok = (not s.contains(\"don't\"))\n  print(ok)\n",
        ),
        (
            "interpolated",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: print(f'no colon in ${s}')\n",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i is null: print(f'no colon in ${s}')\n",
        ),
        (
            "trailing-comment",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: print(\"none\") // JS habit: i == -1\n",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i is null: print(\"none\") // JS habit: i == -1\n",
        ),
        // A tab between the comparison's tokens, and one after it, which stays.
        (
            "tab",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i ==\t-1:\tprint(\"none\")\n",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i is null:\tprint(\"none\")\n",
        ),
        // A raw tab inside a string on the line, and in the call's own
        // text, which main fixed too. The call's
        // help writes the text as an escape, `"\t"`, the same string.
        (
            "tab-in-text",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: print(\"a\tb\")\n",
            "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i is null: print(\"a\tb\")\n",
        ),
        (
            "tab-in-call",
            "fn main():\n  s = \"abc\"\n  if s.indexOf(\"\t\") == -1: print(\"none\")\n",
            "fn main():\n  s = \"abc\"\n  if not s.contains(\"\\t\"): print(\"none\")\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if !fix.status.success() || !text(&fix.stderr).contains("position-null") || fixed != after {
            failures.push(format!("{name}: {}{}\nwrote:\n{fixed}", text(&fix.stdout), text(&fix.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The shapes the rule leaves: the comparison twice on its line, a raw
/// string's text, a list's position and the literal on the left. Each keeps
/// its error, its file byte for byte, and `lsc fix` names no `position-null`.
#[test]
fn lsc_fix_leaves_what_the_help_does_not_name_once() {
    let cases = [
        ("twice", "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  print(f'${i == -1} ${i == -1}')\n"),
        ("raw-text", "fn main():\n  s = \"ab\"\n  ok = (s.indexOf(raw#'a')'b'#) == -1)\n  print(ok)\n"),
        ("list", "fn main():\n  xs = [1, 2]\n  i = xs.indexOf(5)\n  if i == -1: print(\"none\")\n"),
        ("left", "fn main():\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if -1 == i: print(\"none\")\n"),
    ];
    let error = "this `==` is always false: the value is `int in 0..2147483647 | null`, never -1";
    let mut failures = Vec::new();
    for (name, before) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        if fixed != before || said.contains("position-null") || !said.contains(error) {
            failures.push(format!("{name}: {said}\nwrote:\n{fixed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
