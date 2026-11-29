//! `lsc fix`'s `null-string-default` rule (compiler/lsc2/fix_str_null.lsc):
//! a binding of `s.slice(n)` or of the last or first piece of `s.split(sep)`
//! is a `str | null` here and a string in Python and JavaScript, so the
//! first method call on it is "unknown method `length` for `str | null`".
//! `lsc fix` writes `?: ""` after the call in the binding where that is
//! the source language's meaning (Nov 27 2026: a
//! replay of a release, 8 rows in two programs, `gen/find-emails#3`
//! and `new/int-stats#1`).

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
        .join("null-string-default")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// The tail of `find-emails`: the last piece of a split, `.length()` on it.
const TLD: &str = "fn tldOk(domain: str) -> bool:\n  parts = domain.split(\".\")\n  tld = parts.last()\n  tld.length() >= 2\n\nfn main():\n  print(tldOk(\"example.com\"))\n  print(tldOk(\"a.b\"))\n  print(tldOk(\"\"))\n";

const TLD_FIXED: &str = "fn tldOk(domain: str) -> bool:\n  parts = domain.split(\".\")\n  tld = parts.last() ?: \"\"\n  tld.length() >= 2\n\nfn main():\n  print(tldOk(\"example.com\"))\n  print(tldOk(\"a.b\"))\n  print(tldOk(\"\"))\n";

/// `int-stats`'s shape: `slice` from a start of 0 or 1, tested against `""`,
/// then measured. A one-character `"-"` leaves `""`, which the program
/// rejects (`2`), as Python's `"-"[1:]` does.
const DIGITS: &str = "fn digits(trimmed: str) -> int:\n  let is_negative = trimmed.startsWith(\"-\")\n  let digits_start = if is_negative: 1 else: 0\n  let digits_part = trimmed.slice(digits_start)\n  if digits_part == \"\":\n    return -1\n  let n = 0\n  let i = 0\n  while i < digits_part.length():\n    now n = n + 1\n    now i = i + 1\n  n\n\nfn main():\n  print(digits(\"123\"))\n  print(digits(\"-45\"))\n  print(digits(\"-\"))\n  print(digits(\"7\"))\n";

const DIGITS_FIXED: &str = "fn digits(trimmed: str) -> int:\n  let is_negative = trimmed.startsWith(\"-\")\n  let digits_start = if is_negative: 1 else: 0\n  let digits_part = trimmed.slice(digits_start) ?: \"\"\n  if digits_part == \"\":\n    return -1\n  let n = 0\n  let i = 0\n  while i < digits_part.length():\n    now n = n + 1\n    now i = i + 1\n  n\n\nfn main():\n  print(digits(\"123\"))\n  print(digits(\"-45\"))\n  print(digits(\"-\"))\n  print(digits(\"7\"))\n";

/// Each shape the rule writes: `lsc fix` names the rule and writes the file
/// below, which then runs and prints what the source language would.
#[test]
fn lsc_fix_writes_a_default_where_the_source_language_never_had_null() {
    let cases = [
        ("split-last", TLD, TLD_FIXED, "true\nfalse\nfalse\n"),
        (
            "split-first",
            "fn main():\n  parts = \"ab,cd\".split(\",\")\n  head = parts.first()\n  print(head.upper())\n",
            "fn main():\n  parts = \"ab,cd\".split(\",\")\n  head = parts.first() ?: \"\"\n  print(head.upper())\n",
            "AB\n",
        ),
        // The split in the binding itself.
        (
            "split-chained",
            "fn main():\n  let tail = \"a.b.c\".split(\".\").last()\n  print(tail.upper())\n",
            "fn main():\n  let tail = \"a.b.c\".split(\".\").last() ?: \"\"\n  print(tail.upper())\n",
            "C\n",
        ),
        ("slice-name-start", DIGITS, DIGITS_FIXED, "3\n2\n-1\n1\n"),
        (
            "slice-literal",
            "fn main():\n  s = \"hello\"\n  rest = s.slice(1)\n  print(rest.length())\n  past = s.slice(9)\n  print(past.length())\n",
            "fn main():\n  s = \"hello\"\n  rest = s.slice(1) ?: \"\"\n  print(rest.length())\n  past = s.slice(9) ?: \"\"\n  print(past.length())\n",
            "4\n0\n",
        ),
        // An `elif` in the start's `if`, a trailing comment, a `let`.
        (
            "slice-elif-start",
            "fn main():\n  s = \"+5\"\n  k = if s.startsWith(\"-\"): 1 elif s.startsWith(\"+\"): 1 else: 0\n  rest = s.slice(k) // the digits\n  print(rest.length())\n",
            "fn main():\n  s = \"+5\"\n  k = if s.startsWith(\"-\"): 1 elif s.startsWith(\"+\"): 1 else: 0\n  rest = s.slice(k) ?: \"\" // the digits\n  print(rest.length())\n",
            "1\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stdout) + &text(&fix.stderr);
        if !said.contains("null-string-default") || fixed != after {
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

/// The error's help names the edit and says `lsc fix` makes it, exactly
/// where the rule writes.
#[test]
fn the_error_says_lsc_fix_makes_the_edit_where_it_does() {
    let dir = workspace("help", TLD);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("unknown method `length` for `str | null`"), "{said}");
    assert!(
        said.contains("write `parts.last() ?: \"\"` in place of `parts.last()` where `tld` is bound"),
        "{said}"
    );
    assert!(said.contains("`lsc fix <file>` makes this edit at its binding"), "{said}");
}

/// The shapes the rule leaves, each reaching its error: the file stays byte
/// for byte, the error names no `lsc fix` edit, and `lsc fix` names no
/// `null-string-default`.
#[test]
fn lsc_fix_leaves_a_binding_whose_null_may_mean_something() {
    let cases = [
        // A negative start: Python's `s[-1:]` is the tail, not "".
        ("negative-literal-start", "fn main():\n  s = \"abc\"\n  t = s.slice(-1)\n  print(t.length())\n"),
        (
            "negative-start-name",
            "fn main():\n  s = \"abc\"\n  k = -1\n  t = s.slice(k)\n  print(t.length())\n",
        ),
        // A start of no known sign.
        (
            "unknown-start",
            "fn tail(n: int):\n  s = \"abc\"\n  t = s.slice(n)\n  print(t.length())\n\nfn main():\n  tail(1)\n",
        ),
        // A start name that is written again.
        (
            "start-name-reassigned",
            "fn main():\n  s = \"abc\"\n  let k = 1\n  now k = k - 3\n  t = s.slice(k)\n  print(t.length())\n",
        ),
        // Two arguments: an end past the text is `null` here, the whole
        // text there.
        ("two-arguments", "fn main():\n  s = \"abc\"\n  t = s.slice(0, 9)\n  print(t.length())\n"),
        // The binding written again.
        (
            "reassigned",
            "fn main():\n  s = \"abc\"\n  let t = s.slice(1)\n  now t = s.slice(2)\n  print(t.length())\n",
        ),
        // `last` of a list that is not a split's.
        ("last-of-another-list", "fn main():\n  xs = [\"a\", \"b\"]\n  t = xs.last()\n  print(t.length())\n"),
        // A split's list that is `mut` (the only way to change one in place),
        // which the rule refuses.
        (
            "split-list-mut",
            "fn main():\n  mut parts = \"a,b\".split(\",\")\n  now parts.pop()\n  t = parts.last()\n  print(t.length())\n",
        ),
        // An empty or non-literal separator: `"".split("")` has no piece.
        (
            "split-empty-separator",
            "fn main():\n  parts = \"\".split(\"\")\n  t = parts.last()\n  print(t.length())\n",
        ),
        (
            "split-name-separator",
            "fn main():\n  sep = \".\"\n  parts = \"a.b\".split(sep)\n  t = parts.last()\n  print(t.length())\n",
        ),
        // The null is tested in other ways.
        (
            "is-null",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  if t is null:\n    print(\"none\")\n  print(t.length())\n",
        ),
        (
            "coalesce",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  u = t ?: \"x\"\n  print(u)\n  print(t.length())\n",
        ),
        (
            "optional-call",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  print(t?.length())\n  print(t.length())\n",
        ),
        (
            "null-skip",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  xs = [t?]\n  print(xs.length())\n  print(t.length())\n",
        ),
        (
            "pipe-arms",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  shown = if t:\n    | == null: \"none\"\n    | else: \"some\"\n  print(shown)\n  print(t.length())\n",
        ),
        // The program's own `split`, `slice`, `first` or `last`, as a
        // function or a struct's method.
        (
            "own-split-function",
            "fn split(n: int) -> int:\n  n\n\nfn main():\n  parts = \"a.b\".split(\".\")\n  t = parts.last()\n  print(t.length())\n  print(split(2))\n",
        ),
        (
            "own-last-function",
            "fn last(n: int) -> int:\n  n\n\nfn main():\n  parts = \"a.b\".split(\".\")\n  t = parts.last()\n  print(t.length())\n  print(last(2))\n",
        ),
        (
            "own-slice-function",
            "fn slice(n: int) -> int:\n  n\n\nfn main():\n  s = \"abc\"\n  t = s.slice(1)\n  print(t.length())\n  print(slice(2))\n",
        ),
        (
            "own-slice-method",
            "struct Box:\n  text: str\n\n  fn slice(self, n: int) -> str | null:\n    self.text.slice(n)\n\nfn main():\n  s = \"abc\"\n  t = s.slice(1)\n  print(t.length())\n",
        ),
        // A receiver that is a call, not a name.
        ("call-receiver", "fn main():\n  s = \"abc\"\n  print(s.slice(1).length())\n"),
        // A `str | null` from elsewhere.
        (
            "null-from-elsewhere",
            "fn main():\n  s = \"a=b\"\n  v = s.stripPrefix(\"a=\")\n  print(v.length())\n",
        ),
        ("annotated", "fn main():\n  s = \"abc\"\n  t: str | null = s.slice(1)\n  print(t.length())\n"),
        // The null is tested: its meaning is the program's.
        (
            "tested-for-null",
            "fn main():\n  s = \"abc\"\n  t = s.slice(1)\n  if t == null:\n    print(\"none\")\n  print(t.length())\n",
        ),
        // A binding that is not one statement on its line.
        ("multi-line-binding", "fn main():\n  s = \"abc\"\n  t = s.slice(\n    1)\n  print(t.length())\n"),
        ("value-continues", "fn main():\n  s = \"abc\"\n  t = s.slice(1) + \"x\"\n  print(t.length())\n"),
    ];
    let mut failures = Vec::new();
    for (name, before) in cases {
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let checked = text(&check.stderr) + &text(&check.stdout);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        let reaches = if name == "value-continues" {
            "expected `int`, found `str | null`"
        } else {
            "unknown method `length` for `str | null`"
        };
        if !checked.contains(reaches) {
            failures.push(format!("{name}: does not reach its error {reaches}:\n{checked}"));
            continue;
        }
        if fixed != before
            || said.contains("null-string-default")
            || checked.contains("makes this edit at its binding")
        {
            failures.push(format!("{name}: {checked}\n{said}\nwrote:\n{fixed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A `mut` binding of the value is refused: its own `mut` error comes first
/// and names no edit of this rule.
#[test]
fn a_mut_binding_gets_no_default_from_the_check() {
    let dir =
        workspace("mut-binding", "fn main():\n  s = \"abc\"\n  mut t = s.slice(1)\n  print(t.length())\n");
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("`mut` is for a struct"), "{said}");
    assert!(!said.contains("makes this edit at its binding"), "{said}");
}

/// The rule reads the root file only: the same binding in a module the
/// program imports gets no promise and no edit.
#[test]
fn a_binding_in_an_imported_module_is_left() {
    // main.lsc holds the same binding text at the same line number (4) as
    // the module's, in code that compiles, so an edit at the module's line
    // number would land in main.lsc if the root-file gate were gone.
    let lib = "pub fn tldLen(domain: str) -> int:\n  x = domain.trim()\n  parts = x.split(\".\")\n  tld = parts.last()\n  tld.length()\n";
    let main = "import lib\nfn main():\n  parts = \"a.b\".split(\".\")\n  tld = parts.last()\n  print(tld ?: \"\")\n  print(lib.tldLen(\"a.b\"))\n";
    let dir = workspace("module", main);
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("lib/lib.lsc"), lib).unwrap();
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("lib/lib.lsc:5:6: error: unknown method `length` for `str | null`"), "{said}");
    assert!(!said.contains("makes this edit at its binding"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let out = text(&fix.stderr) + &text(&fix.stdout);
    assert!(!out.contains("null-string-default"), "{out}");
    assert_eq!(std::fs::read_to_string(dir.join("lib/lib.lsc")).unwrap(), lib, "{out}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main, "{out}");
}

/// The int-stats program (one of the two replay programs) after `lsc fix`
/// runs on a normal and an edge input and prints what Python would.
#[test]
fn the_int_stats_shape_builds_after_fix_and_prints_the_source_meaning() {
    let dir = workspace("rows", DIGITS);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), DIGITS_FIXED, "{}", text(&fix.stderr));
    let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "3\n2\n-1\n1\n", "{}", text(&ran.stderr));
}
