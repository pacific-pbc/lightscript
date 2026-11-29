//! `lsc fix`'s `never-null` rule (compiler/lsc2/fix_never_null.lsc): a
//! comparison with `null` of a value whose type has no `null`, an error
//! now, takes the value it always had, as its
//! error's help names it, and an `if` that tested only it goes too, so a
//! program that passed before the check passes after `lsc fix`
//! (Nov 25 2026: a ticker row,
//! `v0|zai.glm-5|repair/method-as-function-ticker#1|2`, built and printed
//! `true` on the release before the check, and stopped at it after).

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
        .join("never-null")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// Each shape the rule writes: `lsc fix` names the rule and writes the
/// file below, which then runs and prints what the original printed on the
/// release, where the test was always that value.
#[test]
fn lsc_fix_writes_the_value_a_never_null_test_always_had() {
    let cases = [
        // The ticker row's shape.
        (
            "ticker",
            "fn main[clock]():\n  t = clock.tickerMs(10)\n  v <= t.next()\n  print(v != null)\n",
            "fn main[clock]():\n  t = clock.tickerMs(10)\n  v <= t.next()\n  print(true)\n",
            "true\n",
        ),
        (
            "null-first",
            "fn main():\n  n = 3\n  print(null == n)\n",
            "fn main():\n  n = 3\n  print(false)\n",
            "false\n",
        ),
        (
            "field",
            "struct P:\n  count: int\n\nfn main():\n  p = P(count: 2)\n  ok = p.count != null and p.count > 1\n  print(ok)\n",
            "struct P:\n  count: int\n\nfn main():\n  p = P(count: 2)\n  ok = true and p.count > 1\n  print(ok)\n",
            "true\n",
        ),
        // An `if` that tested only it: under `true` its block stays, one level out; under `false` it goes.
        // The json-keys rows have the `false` shape.
        (
            "if-true",
            "fn main():\n  items = [1, 2]\n  if items != null:\n    if items.length() == 2:\n      print(\"two\")\n  print(\"end\")\n",
            "fn main():\n  items = [1, 2]\n  if items.length() == 2:\n    print(\"two\")\n  print(\"end\")\n",
            "two\nend\n",
        ),
        (
            "if-false",
            "fn main():\n  keys = [\"a\"]\n  if keys == null:\n    print(\"no keys\")\n\n    return\n  print(keys.length())\n",
            "fn main():\n  keys = [\"a\"]\n  print(keys.length())\n",
            "1\n",
        ),
        // An `if` with an `else` keeps both arms, under the literal.
        (
            "if-else",
            "fn main():\n  n = 1\n  if n == null:\n    print(\"none\")\n  else:\n    print(n)\n",
            "fn main():\n  n = 1\n  if false:\n    print(\"none\")\n  else:\n    print(n)\n",
            "1\n",
        ),
        // A trailing comment that repeats the comparison, and a tab between
        // its tokens: the line is read as the check read it.
        (
            "trailing-comment",
            "fn main():\n  n = 3\n  print(n != null) // n != null on the release\n",
            "fn main():\n  n = 3\n  print(true) // n != null on the release\n",
            "true\n",
        ),
        (
            "tab",
            "fn main():\n  n = 3\n  print(n !=\tnull)\n",
            "fn main():\n  n = 3\n  print(true)\n",
            "true\n",
        ),
        // A dead `if` alone in its block keeps `if false:`, so the block is
        // not left empty.
        (
            "alone-in-block",
            "fn main():\n  for k in [1, 2]:\n    if k == null:\n      print(\"none\")\n  print(\"end\")\n",
            "fn main():\n  for k in [1, 2]:\n    if false:\n      print(\"none\")\n  print(\"end\")\n",
            "end\n",
        ),
        // A `###` block after the dead block: a `###` marker before the next
        // line of code keeps the literal.
        (
            "alone-then-block-comment",
            "fn main():\n  for k in [1, 2]:\n    if k == null:\n      continue\n    ###\n    note\n    ###\n  print(\"end\")\n",
            "fn main():\n  for k in [1, 2]:\n    if false:\n      continue\n    ###\n    note\n    ###\n  print(\"end\")\n",
            "end\n",
        ),
        // A `###` block between the dead block and its `else`: its marker
        // keeps the literal, so the `else` is never orphaned.
        (
            "else-after-block-comment",
            "fn main():\n  n = 1\n  if n == null:\n    print(\"none\")\n  ###\n  note\n  ###\n  else:\n    print(n)\n",
            "fn main():\n  n = 1\n  if false:\n    print(\"none\")\n  ###\n  note\n  ###\n  else:\n    print(n)\n",
            "1\n",
        ),
        // A dead `if` alone in a `for`'s block, with a comment after the dead
        // block at the `if`'s own indent: the block's next line of code
        // decides.
        (
            "alone-then-comment",
            "fn main():\n  for k in [1, 2]:\n    if k == null:\n      continue\n    // k is never null\n  print(\"end\")\n",
            "fn main():\n  for k in [1, 2]:\n    if false:\n      continue\n    // k is never null\n  print(\"end\")\n",
            "end\n",
        ),
        // A `###` block before a dead `if` alone in its block: its lines
        // hold no code, so the `for` line opens the block and the literal
        // stays.
        (
            "block-comment-before",
            "fn main():\n  for k in [1, 2]:\n    ###\n    note\n    ###\n    if k == null:\n      continue\n  print(\"end\")\n",
            "fn main():\n  for k in [1, 2]:\n    ###\n    note\n    ###\n    if false:\n      continue\n  print(\"end\")\n",
            "end\n",
        ),
        // Under `true`, a comment indented less than the block keeps its
        // text: only the spaces a line has are cut.
        (
            "shallow-comment",
            "fn main():\n  n = 1\n  if n != null:\n    print(n)\n//  print(\"old\")\n    print(\"end\")\n",
            "fn main():\n  n = 1\n  print(n)\n//  print(\"old\")\n  print(\"end\")\n",
            "1\nend\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stdout) + &text(&fix.stderr);
        if !said.contains("never-null") || fixed != after {
            failures.push(format!("{name}: {said}\nwrote:\n{fixed}"));
            continue;
        }
        let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
        if !ran.status.success() || text(&ran.stdout) != printed {
            failures.push(format!("{name}: run: {}{}", text(&ran.stdout), text(&ran.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The shapes the rule leaves: the comparison twice on its line, a value
/// that is no name or field, the help's text standing only elsewhere on the
/// line (inside a longer name, a field or a string, not at the error's
/// column), and a pipe case's arm, whose line lacks the subject's name. Each keeps its error and its file byte for byte, and
/// `lsc fix` names no `never-null`.
#[test]
fn lsc_fix_leaves_a_never_null_test_its_help_does_not_name_once() {
    let cases = [
        ("twice", "fn main():\n  n = 3\n  print(f'${n != null} ${n != null}')\n"),
        ("call", "fn three() -> int: 3\n\nfn main():\n  print(three() != null)\n"),
        // The help's text inside a longer name or a field: `n != null`
        // stands in `an != null` and in `p.n != null`, but the comparison
        // the error is at is spelled `n!=null`, so neither is it.
        (
            "inside-a-name",
            "fn main():\n  n = 3\n  let an: int | null = null\n  if n!=null and an != null: print(\"x\")\n",
        ),
        (
            "inside-a-field",
            "struct P:\n  n: int | null\n\nfn main():\n  n = 3\n  p = P(n: null)\n  if n!=null and p.n != null: print(\"x\")\n",
        ),
        // With `null` first, the help's text `null != p` stands in
        // `null != p.n`; and the help's text inside a string. Neither is the
        // comparison at the error's column.
        (
            "null-first-inside-a-field",
            "struct P:\n  n: int | null\n\nfn main():\n  p = P(n: null)\n  if null!=p and null != p.n: print(\"x\")\n",
        ),
        ("inside-a-string", "fn main():\n  n = 3\n  if n!=null: print(\"n != null\")\n"),
        // A pipe case's arm tests the subject, whose name its line lacks:
        // the help says to delete the test (tests/help/null-test-pipe-case.lsc).
        (
            "pipe-case",
            "fn main():\n  p = 4\n  shown = if p:\n    | != null: p.text()\n    | else: \"none\"\n  print(shown)\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        if fixed != before || said.contains("never-null") || !said.contains("never `null`") {
            failures.push(format!("{name}: {said}\nwrote:\n{fixed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
