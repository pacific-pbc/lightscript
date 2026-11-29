//! `lsc fix`'s `list-unpack-guarded` rule (compiler/lsc2/fix_list_unpack.lsc):
//! Python's `name, ms, outcome = parts` of a split is an error ("tuple
//! destructuring needs a tuple"); where an exact length check stands before
//! it, or it is in the block of `if parts.length() == N:`, the bind becomes
//! one read by index for each name, which the checker proves from that check
//! (Nov 27 2026; two sample programs, settle-jobs and
//! log-latency-stats). Any other shape keeps its error and its file.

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
        .join("list-unpack")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

const ERROR: &str = "tuple destructuring needs a tuple";

/// Each guarded shape: the `!=` check with an inline or block `return`, a
/// `continue` in a loop, a `break`, a statement between the check and the
/// bind, the `== N` block, and the Python spelling `tuple-parens` writes
/// first. `lsc fix` names the rule, writes the reads, and the program runs.
#[test]
fn lsc_fix_writes_reads_by_index_after_a_length_check() {
    let cases = [
        (
            "return-inline",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3: return \"bad\"\n  (name, ms, outcome) = parts\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n  print(parse(\"x\"))\n",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3: return \"bad\"\n  name = parts[0]\n  ms = parts[1]\n  outcome = parts[2]\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n  print(parse(\"x\"))\n",
            "a/1/ok\nbad\n",
        ),
        (
            "return-block",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3:\n    return \"bad\"\n  (name, ms, outcome) = parts\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n  print(parse(\"x\"))\n",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3:\n    return \"bad\"\n  name = parts[0]\n  ms = parts[1]\n  outcome = parts[2]\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n  print(parse(\"x\"))\n",
            "a/1/ok\nbad\n",
        ),
        (
            "python-spelling",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3: return \"bad\"\n  name, ms, outcome = parts\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 3: return \"bad\"\n  name = parts[0]\n  ms = parts[1]\n  outcome = parts[2]\n  name + \"/\" + ms + \"/\" + outcome\n\nfn main():\n  print(parse(\"a:1:ok\"))\n",
            "a/1/ok\n",
        ),
        (
            "continue",
            "fn main():\n  for line in [\"a:1:ok\", \"bad\", \"b:2:no\"]:\n    parts = line.split(\":\")\n    if parts.length() != 3: continue\n    (name, ms, outcome) = parts\n    print(f'${name} ${ms} ${outcome}')\n",
            "fn main():\n  for line in [\"a:1:ok\", \"bad\", \"b:2:no\"]:\n    parts = line.split(\":\")\n    if parts.length() != 3: continue\n    name = parts[0]\n    ms = parts[1]\n    outcome = parts[2]\n    print(f'${name} ${ms} ${outcome}')\n",
            "a 1 ok\nb 2 no\n",
        ),
        (
            "break",
            "fn main():\n  for line in [\"a:1\", \"bad\", \"b:2\"]:\n    parts = line.split(\":\")\n    if parts.length() != 2:\n      print(\"stop\")\n      break\n    (k, v) = parts\n    print(k + v)\n",
            "fn main():\n  for line in [\"a:1\", \"bad\", \"b:2\"]:\n    parts = line.split(\":\")\n    if parts.length() != 2:\n      print(\"stop\")\n      break\n    k = parts[0]\n    v = parts[1]\n    print(k + v)\n",
            "a1\nstop\n",
        ),
        (
            "statement-between",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  n = parts.length()\n  (k, v) = parts\n  print(f'${k}${v}${n}')\n",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  n = parts.length()\n  k = parts[0]\n  v = parts[1]\n  print(f'${k}${v}${n}')\n",
            "a12\n",
        ),
        // The line as the file holds it: a trailing comment goes after the
        // last read; a tab between tokens and trailing spaces are not
        // kept; a CRLF file keeps its line ends. (A tab in the indent is a
        // lexer error, so no bind reaches the rule with one.)
        (
            "trailing-comment",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  (k, v) = parts // the pair\n  print(k + v)\n",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  k = parts[0]\n  v = parts[1] // the pair\n  print(k + v)\n",
            "a1\n",
        ),
        (
            "trailing-hash-comment",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  (k, v) = parts # the pair\n  print(k + v)\n",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  k = parts[0]\n  v = parts[1] # the pair\n  print(k + v)\n",
            "a1\n",
        ),
        (
            "tab-between-tokens",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  (k,\tv) =\tparts\n  print(k + v)\n",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  k = parts[0]\n  v = parts[1]\n  print(k + v)\n",
            "a1\n",
        ),
        (
            "trailing-spaces",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  (k, v) = parts   \n  print(k + v)\n",
            "fn main():\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  k = parts[0]\n  v = parts[1]\n  print(k + v)\n",
            "a1\n",
        ),
        (
            "crlf",
            "fn main():\r\n  parts = \"a:1\".split(\":\")\r\n  if parts.length() != 2: return\r\n  (k, v) = parts\r\n  print(k + v)\r\n",
            "fn main():\r\n  parts = \"a:1\".split(\":\")\r\n  if parts.length() != 2: return\r\n  k = parts[0]\r\n  v = parts[1]\r\n  print(k + v)\r\n",
            "a1\n",
        ),
        (
            "equals-block",
            "fn main():\n  parts = \"k:v\".split(\":\")\n  if parts.length() == 2:\n    (k, v) = parts\n    print(k + v)\n",
            "fn main():\n  parts = \"k:v\".split(\":\")\n  if parts.length() == 2:\n    k = parts[0]\n    v = parts[1]\n    print(k + v)\n",
            "kv\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stdout) + &text(&fix.stderr);
        if !said.contains("list-unpack-guarded") || fixed != after {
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

/// The shapes the rule leaves, each beside a guarded control that it
/// writes: no check, a `<`, `>`, `<=` or `>=` check (a longer list passes
/// `<`, which Python's unpacking raised on), a count that is not the names',
/// a guard that falls through or has an `else` after it, `parts` changed
/// between the check and the bind, a `_` in the pattern, and a right side
/// that is a call. Each keeps
/// its error, its help promises no edit, and `lsc fix` leaves the file.
#[test]
fn lsc_fix_leaves_a_list_bind_no_exact_check_guards() {
    let cases = [
        ("no-guard", "  parts = \"a:1\".split(\":\")\n  (k, v) = parts\n  print(k + v)\n"),
        (
            "less-than",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() < 2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "count-mismatch",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 3: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "rebound",
            "  let parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  now parts = \"a:1:2\".split(\":\")\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "underscore",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  (k, _) = parts\n  print(k)\n",
        ),
        (
            "call",
            "  if \"a:1\".split(\":\").length() != 2: return\n  (k, v) = \"a:1\".split(\":\")\n  print(k + v)\n",
        ),
        (
            "guard-falls-through",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: print(\"odd\")\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "else-after-guard",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  else:\n    print(\"x\")\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "greater-than",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() > 2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "at-most",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() <= 2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "at-least",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() >= 2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "reassigned",
            "  let mut parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  now parts = [\"a\", \"b\"]\n  (k, v) = parts\n  print(k + v)\n",
        ),
    ];
    // `parts` changed in place between the check and the bind, by each
    // method that changes a list. (`let`, `mut` and `for` of the name again,
    // `parts = ...` and `parts: ...` are errors of their own: LightScript has
    // no shadowing, so no bind reaches the rule after one.)
    let mut cases: Vec<(String, String)> =
        cases.iter().map(|(n, b)| (n.to_string(), b.to_string())).collect();
    for call in ["push(\"x\")", "tryPush(\"x\")", "pop()", "insert(0, \"x\")", "remove(0)"] {
        let method = call.split('(').next().unwrap();
        cases.push((
            format!("changed-by-{method}"),
            format!("  let mut parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  now parts.{call}\n  (k, v) = parts\n  print(k + v)\n"),
        ));
    }
    let control = "fn control() -> str:\n  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return \"bad\"\n  (k, v) = parts\n  k + v\n\n";
    let mut failures = Vec::new();
    for (name, body) in cases {
        let before = format!("fn main():\n{body}");
        let dir = workspace(&name, &before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let checked = text(&check.stderr) + &text(&check.stdout);
        if fixed != before
            || said.contains("list-unpack-guarded")
            || !checked.contains(ERROR)
            || checked.contains("makes this edit")
        {
            failures.push(format!("{name}: {said}\ncheck: {checked}\nwrote:\n{fixed}"));
            continue;
        }
        // The same program with the guarded control beside it: the control
        // is written and the refused bind keeps its error.
        let both = format!("{control}{before}");
        let dir = workspace(&format!("{name}-beside"), &both);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let wanted = both.replace("  (k, v) = parts\n  k + v", "  k = parts[0]\n  v = parts[1]\n  k + v");
        if fixed != wanted {
            failures.push(format!(
                "{name}-beside: {}{}\nwrote:\n{fixed}",
                text(&fix.stdout),
                text(&fix.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The refusals of the strict reading that `list-destructure`'s lenient one
/// does not make, each shape a bind that keeps its error: the test
/// spelled with two spaces or none, an `elif` as the test, an `elif` after
/// the guard, an `==` test with another test between it and the bind, and
/// `parts` rebound inside an `==` block. (`<`, `>=`, an `else` after the
/// guard and a rebind after the guard's block are in
/// `lsc_fix_leaves_a_list_bind_no_exact_check_guards`; `if xs.length() != 2:
/// return` with a block below its inline `return` is a parse error, so no
/// program reaches the rule with it.)
#[test]
fn lsc_fix_leaves_a_list_bind_the_strict_reading_refuses() {
    let cases = [
        (
            "two-spaces",
            "  parts = \"a:1\".split(\":\")\n  if parts.length()  != 2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "no-spaces",
            "  parts = \"a:1\".split(\":\")\n  if parts.length()!=2: return\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "elif-test",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() == 3:\n    print(\"three\")\n  elif parts.length() == 2:\n    (k, v) = parts\n    print(k + v)\n",
        ),
        (
            "elif-after-guard",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 2: return\n  elif parts.length() == 5: print(\"five\")\n  (k, v) = parts\n  print(k + v)\n",
        ),
        (
            "eq-not-nearest",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() == 2:\n    if parts.length() > 0:\n      (k, v) = parts\n      print(k + v)\n",
        ),
        (
            "eq-rebound",
            "  let mut parts = \"a:1\".split(\":\")\n  if parts.length() == 2:\n    now parts = [\"a\", \"b\"]\n    (k, v) = parts\n    print(k + v)\n",
        ),
        // A multi-line string whose last statement ends the guard's block:
        // nothing in it exits.
        (
            "string-last-no-exit",
            "  parts = \"a:1\".split(\":\")\n  if parts.length() != 2:\n    note = \"\n      odd\n    \"\n  (k, v) = parts\n  print(k + v)\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, body) in cases {
        let before = format!("fn main():\n{body}");
        let dir = workspace(name, &before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let checked = text(&check.stderr) + &text(&check.stdout);
        if fixed != before
            || said.contains("list-unpack-guarded")
            || !checked.contains(ERROR)
            || checked.contains("makes this edit")
        {
            failures.push(format!("{name}: {said}\ncheck: {checked}\nwrote:\n{fixed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A multi-line string's inner lines start no token, so the strict reading
/// follows the tokens, where main's line walk read them as lines: a `!=` guard
/// whose body is a `return` of a multi-line string, one whose inner line starts
/// with `else`, a body with a multi-line string before a real `return` (which
/// main wrote too; it pins that the string's lines do not end the block), and a
/// multi-line string left of the bind, between an `!=` or an `==` test and the
/// bind. Each is written, and the typer's help promises the edit.
#[test]
fn lsc_fix_reads_a_guard_through_a_multi_line_string() {
    let cases = [
        (
            "return-of-string",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 2:\n    return \"\n      bad\n    \"\n  (k, v) = parts\n  k + v\n",
        ),
        (
            "else-line-in-string",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 2:\n    return \"\nelse\n      bad\n    \"\n  (k, v) = parts\n  k + v\n",
        ),
        (
            "string-then-exit",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 2:\n    note = \"\n      odd\n    \"\n    return note\n  (k, v) = parts\n  k + v\n",
        ),
        (
            "string-left-of-bind-after-ne",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() != 2: return \"bad\"\n  note = \"\nleft\n  \"\n  if note.length() == 0: return \"bad\"\n  (k, v) = parts\n  k + v\n",
        ),
        (
            "string-left-of-bind-in-eq",
            "fn parse(arg: str) -> str:\n  parts = arg.split(\":\")\n  if parts.length() == 2:\n    note = \"\nleft\n    \"\n    if note.length() == 0: return \"bad\"\n    (k, v) = parts\n    return k + v\n  \"bad\"\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, body) in cases {
        let before = format!("{body}\nfn main():\n  print(parse(\"a:1\"))\n");
        let before = before.as_str();
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let checked = text(&check.stderr) + &text(&check.stdout);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        let mut wanted = String::new();
        for line in before.split_inclusive('\n') {
            if line.trim() == "(k, v) = parts" {
                let pad = &line[..line.len() - line.trim_start().len()];
                wanted.push_str(&format!("{pad}k = parts[0]\n{pad}v = parts[1]\n"));
            } else {
                wanted.push_str(line);
            }
        }
        if !checked.contains("makes this edit") || !said.contains("list-unpack-guarded") || fixed != wanted {
            failures.push(format!("{name}: {said}\ncheck: {checked}\nwrote:\n{fixed}\nwanted:\n{wanted}"));
            continue;
        }
        // The fixed program checks and runs: each prints `a1`.
        let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
        if !ran.status.success() || text(&ran.stdout) != "a1\n" {
            failures.push(format!("{name}: run: {}{}", text(&ran.stdout), text(&ran.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
