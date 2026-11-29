//! `s[i]` on a `str`, which has no index: `lsc fix`'s `str-index`
//! (compiler/lsc2/fix_str_index.lsc). (a) A loop whose counter starts at 0, steps by one, stops at
//! `s.length()` and only indexes `s` becomes `for c in s.chars():`; (b)
//! anywhere else `s[e]` is `(s.chars().get(e) ?: return OutOfRange())`, with
//! `| OutOfRange` up the call chain. Each shape runs on ASCII text and on
//! text with a multi-byte character ("café", and "Ébc" at index 2, where a
//! byte slice would read "b").

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_str_index")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `lsc fix` on `source`, checks each of `lines` is in the result and
/// none of `gone`, and that the fixed program prints `out` under
/// `lsc run --dev`, exiting 0.
fn fixed_runs(name: &str, source: &str, lines: &[&str], gone: &[&str], out: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{name}: lsc fix failed:\n{said}\n{fixed}");
    assert!(said.contains("str-index at"), "{name}: str-index did not fire:\n{said}\n{fixed}");
    for line in lines {
        assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
    }
    for word in gone {
        assert!(!fixed.contains(word), "{name}: `{word}` still in:\n{fixed}");
    }
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), out, "{name}: {}\n{fixed}", text(&run.stderr));
    assert!(run.status.success(), "{name}: {}\n{fixed}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Part (a): a `while` counter that names the character on the body's
/// first line. The loop is right on "café" too: `é` is one character.
#[test]
fn a_while_counter_becomes_a_loop_over_chars() {
    fixed_runs(
        "while-named",
        r#"fn count(s: str) -> int:
  let n = 0
  let i = 0
  while i < s.length():
    c = s[i]
    if c == "a" or c == "é": now n = n.add(1, saturate)
    now i = i + 1
  n

fn main():
  print(count("banana"))
  print(count("café"))
"#,
        &[
            "  for c in s.chars():\n    if c == \"a\" or c == \"é\": now n = n.add(1, saturate)\n  n\n",
            "fn count(s: str) -> int:\n  let n = 0\n  for c",
        ],
        &["let i", "now i", "OutOfRange"],
        "3\n2\n",
    );
}

/// Part (a): a counter whose uses are all `s[i]`, with no name for the
/// character: each is a fresh name, `c`.
#[test]
fn a_while_counter_without_a_name_takes_a_fresh_one() {
    fixed_runs(
        "while-fresh",
        r#"fn spaces(s: str) -> int:
  let n = 0
  let i = 0
  while i < s.length():
    if s[i] == " " or s[i] == "é": now n = n.add(1, saturate)
    now i = i.add(1, saturate)
  n

fn main():
  print(spaces("a b c"))
  print(spaces("café au lait"))
"#,
        &["  for c in s.chars():\n    if c == \" \" or c == \"é\": now n = n.add(1, saturate)\n  n\n"],
        &["let i", "now i", "OutOfRange"],
        "2\n3\n",
    );
}

/// Part (a): a step written without `now`, an error the check reaches only
/// after the index: the rewrite deletes the line, and the loop runs on
/// "café" (int-stats#1|3 and |4 of qwen3-coder-next).
#[test]
fn a_step_without_now_still_takes_the_loop() {
    fixed_runs(
        "bare-step",
        r#"fn digits(s: str) -> bool:
  let i = 0
  while i < s.length():
    c = s[i]
    if c < "0" or c > "9":
      return false
    i = i + 1
  true

fn main():
  print(digits("123"))
  print(digits("1é3"))
"#,
        &["  for c in s.chars():\n    if c < \"0\" or c > \"9\":\n      return false\n  true\n"],
        &["let i", "i = i + 1"],
        "true\nfalse\n",
    );
}

/// Part (a): a loop bounded by a name bound only to `s.length()`.
#[test]
fn a_loop_bounded_by_a_length_name_becomes_a_loop_over_chars() {
    fixed_runs(
        "length-bound",
        r#"fn main():
  s = "café"
  n = s.length()
  let i = 0
  while i < n:
    print(s[i])
    now i = i + 1
"#,
        &["  for c in s.chars():\n    print(c)\n"],
        &["let i", "now i", "length"],
        "c\na\nf\né\n",
    );
}

/// Part (a): `for i in 0..s.length():`, which `range-loops` writes as
/// `0.until(s.length())` first.
#[test]
fn a_for_counter_becomes_a_loop_over_chars() {
    fixed_runs(
        "for-until",
        r#"fn upper(s: str) -> int:
  let n = 0
  for i in 0..s.length():
    ch = s[i]
    if ch == "A" or ch == "É": now n = n.add(1, saturate)
  n

fn main():
  print(upper("AbA"))
  print(upper("Écart"))
"#,
        &["  for ch in s.chars():\n    if ch == \"A\" or ch == \"É\": now n = n.add(1, saturate)\n"],
        &["until", "OutOfRange"],
        "2\n1\n",
    );
}

/// Loops part (a) leaves whose counter is not a pure byte cursor over `s`
/// keep their error (part (c) does not take them either: a bound by
/// another name, a reassigned `s`); the help names the condition that
/// failed (part (c)).
#[test]
fn loops_part_a_leaves_keep_their_error() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "reassigned-after-length",
            "fn main():\n  let s = \"abc\"\n  n = s.length()\n  now s = \"é\"\n  let i = 0\n  while i < n:\n    print(s[i])\n    now i = i + 1\n",
            "`lsc fix` leaves this loop, as `s` is reassigned after its length is taken",
        ),
        (
            "other-bound",
            "fn main():\n  s = \"Ébc\"\n  n = 2\n  let i = 0\n  while i < n:\n    print(s[i])\n    now i = i + 1\n",
            "`lsc fix` leaves this loop, as its bound is not `s.length()`",
        ),
        (
            "reassigned",
            "fn main():\n  let t = \"axbx\"\n  let i = 0\n  while i < t.length():\n    if t[i] == \"x\":\n      now t = \"x\"\n    now i = i + 1\n",
            "`lsc fix` leaves this loop, as its body reassigns `t`",
        ),
    ];
    for (name, source, why) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr);
        assert!(!said.contains("str-index at"), "{name}: {said}\n{fixed}");
        assert!(!fixed.contains("chars()"), "{name}: {fixed}\n{said}");
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let stderr = text(&check.stderr);
        assert!(stderr.contains(why), "{name}: `{why}` not in:\n{stderr}\n{fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Part (b) on a literal index, on "Ébc", whose character at index 2 is
/// "c" (a byte slice reads "b").
#[test]
fn b_reads_the_character_at_an_index() {
    fixed_runs(
        "literal",
        "fn main():\n  s = \"Ébc\"\n  print(s[2])\n  print(s[0])\n",
        &[
            "  print(s.chars().get(2) ?: return OutOfRange())\n  print(s.chars().get(0) ?: return OutOfRange())\n",
            "fn main() -> null | OutOfRange:",
        ],
        &[],
        "c\nÉ\n",
    );
}

/// Part (b) on names: `s[k]`, `s[k + 1]`, `s[2 * k]`.
#[test]
fn b_reads_by_a_name_and_a_sum() {
    fixed_runs(
        "name-sum",
        "fn main():\n  s = \"Ébc\"\n  k = 1\n  print(s[k])\n  print(s[k + 1])\n  print(s[2 * k])\n",
        &[
            "  print(s.chars().get(k) ?: return OutOfRange())\n",
            "  print(s.chars().get(k.add(1, saturate)) ?: return OutOfRange())\n",
            "  print(s.chars().get(2.mul(k, saturate)) ?: return OutOfRange())\n",
        ],
        &[],
        "b\nc\nc\n",
    );
}

/// The last character, by `s.length() - 1` and by `-1`, on "café".
#[test]
fn b_reads_the_last_character() {
    fixed_runs(
        "last",
        "fn main():\n  s = \"café\"\n  print(s[s.length() - 1])\n  print(s[-1])\n",
        &["  print(s.lastChar() ?: return OutOfRange())\n  print(s.lastChar() ?: return OutOfRange())\n"],
        &[],
        "é\né\n",
    );
}

/// The signature chain: the function that reads gains `| OutOfRange`, a
/// function with no return type gains `-> null | OutOfRange` and a closing
/// `null`, each call gets `!`, up to `main`.
#[test]
fn b_passes_out_of_range_up_to_main() {
    fixed_runs(
        "chain",
        r#"fn third(s: str) -> str:
  s[2]

fn shout(s: str) -> str:
  third(s) + "!"

fn show(s: str):
  print(shout(s))

fn main():
  show("Ébc")
  show("abc")
"#,
        &[
            "fn third(s: str) -> str | OutOfRange:\n  (s.chars().get(2) ?: return OutOfRange())\n",
            "fn shout(s: str) -> str | OutOfRange:\n  third(s)! + \"!\"\n",
            "fn show(s: str) -> null | OutOfRange:\n  print(shout(s)!)\n  null\n",
            "fn main() -> null | OutOfRange:\n  show(\"Ébc\")!\n  show(\"abc\")!\n",
        ],
        &[],
        "c!\nc!\n",
    );
}

/// What keeps its error: an index that is a call, an assignment, a method
/// after `]`, a comparison with an integer, an index in a closure, a
/// function in the chain called from a closure, and a byte offset: an index from `indexOf` or
/// `length()`, through a name or not, and a negative index or `length() - k` other than the last
/// character's, each on "café".
#[test]
fn b_leaves_what_it_does_not_take() {
    let cases: [(&str, &str); 12] = [
        // A chain function called from a top-level `const`.
        (
            "const-caller",
            "fn first(s: str) -> str:\n  s[0]\n\nconst C: str = first(\"abc\")\n\nfn main():\n  print(C)\n",
        ),
        // Round 6: an index from a parameter, and any `-`.
        (
            "parameter",
            "fn after(s: str, i: int) -> str:\n  s[i + 1]\n\nfn main():\n  print(after(\"café\", 1))\n",
        ),
        ("index-of", "fn main():\n  s = \"café:x\"\n  print(s[s.indexOf(\":\") ?: 0])\n"),
        ("index-of-name", "fn main():\n  s = \"café:x\"\n  k = (s.indexOf(\":\") ?: 0) + 1\n  print(s[k])\n"),
        ("length-name", "fn main():\n  s = \"café\"\n  n = s.length()\n  print(s[n - 2])\n"),
        ("minus-two", "fn main():\n  s = \"café\"\n  print(s[-2])\n"),
        ("length-minus-two", "fn main():\n  s = \"café\"\n  print(s[s.length() - 2])\n"),
        ("call-index", "fn at() -> int:\n  1\n\nfn main():\n  s = \"abc\"\n  print(s[at()])\n"),
        ("method-after", "fn main():\n  s = \"a1\"\n  print(s[1].upper())\n"),
        ("number", "fn main():\n  s = \"abc\"\n  print(s[0] - char'a')\n"),
        ("closure", "fn main():\n  s = \"abc\"\n  print([0, 1].map(i => s[i]))\n"),
        (
            "passed-on",
            "fn first(s: str) -> str:\n  s[0]\n\nfn apply(s: str, f: (str) -> str) -> str:\n  f(s)\n\nfn main():\n  r = apply(\"abc\"): x => first(x)\n  print(r)\n",
        ),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr);
        assert!(!said.contains("str-index at"), "{name}: {said}\n{fixed}");
        assert!(!fixed.contains("chars()"), "{name}: {fixed}\n{said}");
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let stderr = text(&check.stderr);
        assert!(stderr.contains("cannot index a value of type `str`"), "{name}: {stderr}\n{fixed}");
        // Nor does the help promise an edit the rule won't make.
        assert!(!stderr.contains("`lsc fix` makes this edit"), "{name}: {stderr}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// An index built from `length()` keeps its error, and its help shows the
/// count the model meant, in characters.
#[test]
fn a_length_index_shows_char_count() {
    let dir = workspace("char-count", "fn main():\n  s = \"abcé\"\n  n = s.length()\n  print(s[n - 3])\n");
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(
        stderr.contains("`s.chars().get(s.charCount().sub(3, saturate)) ?: return OutOfRange()`"),
        "{stderr}"
    );
    assert!(!stderr.contains("`lsc fix` makes this edit"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One program: its name, its main.lsc, and a module file's path and text.
type Case<'a> = (&'a str, &'a str, Option<(&'a str, &'a str)>);

/// The rule and its help read the root module's own text, whatever the
/// program imports: lsc's hidden module (`stdio.prompt`), an `lsc/...`
/// package, a module of the program's own. Each keeps the promise and is
/// fixed; an index inside the program's own module is left, with no
/// promise.
#[test]
fn the_root_module_is_fixed_whatever_it_imports() {
    let cases: [Case; 3] = [
        (
            "hidden-module",
            "fn main[stdio]():\n  s = \"Ébc\"\n  print(s[2])\n  _ <= stdio.prompt(\"> \")\n",
            None,
        ),
        ("lsc-package", "import lsc/path\n\nfn main():\n  s = path.base(\"/a/Ébc\")\n  print(s[2])\n", None),
        (
            "own-module",
            "import words\n\nfn main():\n  s = words.word()\n  print(s[2])\n",
            Some(("words/words.lsc", "pub fn word() -> str:\n  \"Ébc\"\n")),
        ),
    ];
    for (name, source, module) in cases {
        let dir = workspace(name, source);
        if let Some((path, text)) = module {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let stderr = text(&check.stderr);
        assert!(stderr.contains("`lsc fix` makes this edit"), "{name}: {stderr}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(
            fixed.contains("print(s.chars().get(2) ?: return OutOfRange())"),
            "{name}: {}\n{fixed}",
            text(&fix.stderr)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    // An index in the program's own module: left, no promise.
    let dir = workspace("in-module", "import words\n\nfn main():\n  print(words.first(\"abc\"))\n");
    std::fs::create_dir_all(dir.join("words")).unwrap();
    std::fs::write(dir.join("words").join("words.lsc"), "pub fn first(s: str) -> str:\n  s[0]\n").unwrap();
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(stderr.contains("cannot index a value of type `str`"), "{stderr}");
    assert!(!stderr.contains("`lsc fix` makes this edit"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs `lsc fix` on `source`, checks each of `lines` is in the result,
/// and that the fixed program prints `out` and then stops with
/// `OutOfRange`: its last call reads inside a multi-byte character, by
/// byte (part (c)).
fn fixed_then_out_of_range(name: &str, source: &str, lines: &[&str], out: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{name}: lsc fix failed:\n{said}\n{fixed}");
    for line in lines {
        assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
    }
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), out, "{name}: {}\n{fixed}", text(&run.stderr));
    assert!(!run.status.success(), "{name}: {fixed}");
    assert!(text(&run.stderr).contains("OutOfRange"), "{name}: {}\n{fixed}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Part (c), byte cursors: a scanner whose
/// cursor steps in inner loops and feeds `slice(start, i)` reads by byte;
/// right on ASCII, and loud (`OutOfRange`) inside "café"'s `é`.
#[test]
fn c_a_scanner_with_inner_loops_and_a_slice_reads_by_byte() {
    fixed_then_out_of_range(
        "cursor-words",
        r#"fn words(text: str) -> int:
  let n = 0
  let i = 0
  while i < text.length():
    while i < text.length() and text[i] == " ":
      now i = i + 1
    start = i
    while i < text.length() and text[i] != " ":
      now i = i + 1
    if start < i:
      w = text.slice(start, i) ?: ""
      if w.length() > 0: now n = n.add(1, saturate)
  n

fn main():
  print(words("ab cd  e"))
  print(words("café au lait"))
"#,
        &[
            "    while i < text.length() and (text.slice(i, i.add(1, saturate)) ?: return OutOfRange()) == \" \":\n",
            "fn words(text: str) -> int | OutOfRange:",
        ],
        "3\n",
    );
}

/// Part (c): a cursor that steps by 2 and skips with `continue`.
#[test]
fn c_a_cursor_stepping_by_two_with_continue_reads_by_byte() {
    fixed_then_out_of_range(
        "cursor-pairs",
        r#"fn evens(s: str) -> str:
  let out = ""
  let i = 0
  while i < s.length():
    if s[i] == "-":
      now i = i + 1
      continue
    now out = out + s[i]
    now i = i + 2
  out

fn main():
  print(evens("aXbY-cZ"))
  print(evens("é1"))
"#,
        &["    now out = out + (s.slice(i, i.add(1, saturate)) ?: return OutOfRange())\n"],
        "abc\n",
    );
}

/// What part (c) leaves: a cursor whose value is also data (a column
/// number), and a string reassigned in the function.
#[test]
fn c_leaves_a_cursor_that_is_also_data() {
    let cases: [(&str, &str); 2] = [
        (
            "cursor-as-data",
            "fn cols(s: str) -> int:\n  let i = 0\n  let last = 0\n  while i < s.length():\n    if s[i] == \",\":\n      now last = i + 1\n    now i = i + 2\n  last\n\nfn main():\n  print(cols(\"a,b\"))\n",
        ),
        (
            "cursor-reassigned",
            "fn scan(t: str) -> int:\n  let s = t\n  let i = 0\n  let n = 0\n  while i < s.length():\n    if s[i] == \"x\": now s = \"\"\n    now i = i + 2\n    now n = n.add(1, saturate)\n  n\n\nfn main():\n  print(scan(\"axbx\"))\n",
        ),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr);
        assert!(!said.contains("str-index at"), "{name}: {said}\n{fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Part (c) takes the plain counter loops part (a) leaves, since their
/// counter is a byte cursor too: a bound of
/// `s.length() - 1`, a search loop read after it, a test
/// of `i == s.length() - 1`, a lookahead, a step first, a `continue`
/// before the step, and a counter set outside an outer loop. Each `s[...]`
/// is the byte read.
#[test]
fn c_takes_the_counter_loops_part_a_leaves() {
    let cases: [(&str, &str); 7] = [
        (
            "c-outer-loop",
            "fn main():\n  words = [\"ab\", \"cd\"]\n  let i = 0\n  for w in words:\n    while i < w.length():\n      print(w[i])\n      now i = i + 1\n",
        ),
        (
            "c-lookahead",
            "fn main():\n  s = \"aab\"\n  let i = 0\n  while i < s.length():\n    if s[i] == s[i + 1]: print(\"pair\")\n    now i = i + 1\n",
        ),
        (
            "c-step-first",
            "fn main():\n  s = \"abé\"\n  let i = 0\n  while i < s.length():\n    now i = i + 1\n    print(s[i])\n",
        ),
        (
            "c-continue",
            "fn main():\n  s = \"a b\"\n  let i = 0\n  while i < s.length():\n    if s[i] == \" \": continue\n    print(s[i])\n    now i = i + 1\n",
        ),
        (
            "c-length-minus-one",
            "fn main():\n  s = \"abé\"\n  let i = 0\n  while i < s.length() - 1:\n    print(s[i])\n    now i = i + 1\n",
        ),
        (
            "c-search",
            "fn main():\n  s = \"ab:c\"\n  let i = 0\n  while i < s.length():\n    if s[i] == \":\": break\n    now i = i + 1\n  found = i < s.length()\n  print(found)\n",
        ),
        (
            "c-last-test",
            "fn main():\n  s = \"abé\"\n  let i = 0\n  while i < s.length():\n    if i == s.length() - 1: print(s[i])\n    now i = i + 1\n",
        ),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr);
        assert!(said.contains("str-index at"), "{name}: {said}\n{fixed}");
        assert!(fixed.contains(".slice(") && fixed.contains("?: return OutOfRange()"), "{name}: {fixed}");
        // No character read (the guard's comment names `chars()`).
        assert!(!fixed.contains(".chars().get(") && !fixed.contains(".chars():"), "{name}: {fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    // One of them run: a lookahead, right on ASCII, loud inside `é`.
    fixed_then_out_of_range(
        "c-lookahead-run",
        "fn pairs(s: str) -> int:\n  let n = 0\n  let i = 0\n  while i < s.length() - 1:\n    if s[i] == s[i + 1]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(pairs(\"aabb\"))\n  print(pairs(\"éé\"))\n",
        &[
            "    if (s.slice(i, i.add(1, saturate)) ?: return OutOfRange()) == (s.slice(i.add(1, saturate), i.add(1, saturate).add(1, saturate)) ?: return OutOfRange()):",
        ],
        "2\n",
    );
}

/// A literal counts characters in the model's Python, so a cursor seeded,
/// compared or read with one other than 0 keeps its error: on "Ébc" a counter from 2 would read "b"
/// by byte where Python reads "c".
#[test]
fn c_leaves_a_cursor_with_a_literal_that_counts_characters() {
    let cases: [(&str, &str); 4] = [
        (
            "c-from-two",
            "fn main():\n  s = \"Ébc\"\n  let i = 2\n  while i < s.length():\n    print(s[i])\n    now i = i + 1\n",
        ),
        (
            "c-from-one",
            "fn main():\n  s = \"Ébc\"\n  let i = 1\n  while i < s.length():\n    print(s[i])\n    now i = i + 1\n",
        ),
        (
            "c-compared-two",
            "fn main():\n  s = \"éab\"\n  let i = 0\n  while i < s.length():\n    if i == 2: print(s[i])\n    now i = i + 1\n",
        ),
        ("c-minus-from-two", "fn main():\n  s = \"café\"\n  let i = 2\n  print(s[i - 1])\n"),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr);
        assert!(!said.contains("str-index at"), "{name}: {said}\n{fixed}");
        assert!(!fixed.contains(".slice(i"), "{name}: {fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Part (b) goes before part (c): a literal index counts characters and is
/// read by character, then the cursor's index by byte, each in its round.
#[test]
fn b_before_c_in_one_function() {
    fixed_then_out_of_range(
        "b-then-c",
        r#"fn scan(s: str) -> int:
  first = s[0]
  let n = 0
  let i = 0
  while i < s.length() - 1:
    if s[i] == first: now n = n.add(1, saturate)
    now i = i + 1
  n

fn main():
  print(scan("abab"))
  print(scan("aé"))
"#,
        &[
            "  first = s.chars().get(0) ?: return OutOfRange()\n",
            "    if (s.slice(i, i.add(1, saturate)) ?: return OutOfRange()) == first:",
        ],
        "2\n",
    );
}

/// Part (c)'s guard: `if s.length() != s.charCount(): return OutOfRange()`
/// where `s` takes its value, so on ASCII every byte read is Python's
/// character and any other text is loud before the first read. The three
/// shapes an earlier review found reading on by byte: a
/// read gated by another counter, steps that add up past 2, and an offset
/// built of ones; and a lookbehind `s[i - 1]` from 0. Each runs on ASCII as
/// Python does and returns `OutOfRange` on accented text.
#[test]
fn c_guards_its_string_to_ascii() {
    fixed_then_out_of_range(
        "c-gated",
        "fn third(s: str) -> str:\n  let out = \"\"\n  let k = 0\n  let i = 0\n  while i < s.length() - 1:\n    if k == 2: now out = s[i]\n    now k = k + 1\n    now i = i + 1\n  out\n\nfn main():\n  print(third(\"xabc\"))\n  print(third(\"éabc\"))\n",
        &[
            "fn third(s: str) -> str | OutOfRange:\n  // lsc fix: this reads `s` by byte; text with a non-ASCII character returns OutOfRange here (read it with `s.chars()` to take any text)\n  if s.length() != s.charCount(): return OutOfRange()\n",
        ],
        "b\n",
    );
    fixed_then_out_of_range(
        "c-steps-add-up",
        "fn evens(s: str) -> str:\n  let out = \"\"\n  let i = 0\n  while i < s.length():\n    now out = out + s[i]\n    now i = i + 2 + 2\n  out\n\nfn main():\n  print(evens(\"abcde\"))\n  print(evens(\"aébc\"))\n",
        &["  if s.length() != s.charCount(): return OutOfRange()\n"],
        "ae\n",
    );
    fixed_then_out_of_range(
        "c-lookbehind",
        "fn repeats(s: str) -> int:\n  let n = 0\n  let i = 0\n  while i < s.length():\n    if i > 0 and s[i - 1] == s[i]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(repeats(\"aabbc\"))\n  print(repeats(\"éé\"))\n",
        &["s.slice(i.sub(1, saturate), i.sub(1, saturate).add(1, saturate)) ?: return OutOfRange()"],
        "2\n",
    );
}

/// A read the model already gave a fallback (`c = s[i] ?: return null`,
/// json-patch#1|1 to |4) keeps it: the read is written bare, and the rule
/// adds no `OutOfRange`.
#[test]
fn a_models_own_fallback_is_kept() {
    fixed_runs(
        "own-fallback",
        "fn second(s: str) -> str | null:\n  c = s[1] ?: return null\n  c\n\nfn main():\n  print(second(\"Ébc\") ?: \"none\")\n  print(second(\"a\") ?: \"none\")\n",
        &["  c = s.chars().get(1) ?: return null\n", "fn second(s: str) -> str | null:\n"],
        &["OutOfRange"],
        "b\nnone\n",
    );
}

/// The model's own `?:` in part (c) and on `s[-1]`. In part (c) the read is bare but the guard
/// still returns
/// `OutOfRange`, so the chain is written; `s[-1] ?: return null` adds no
/// `OutOfRange` at all.
#[test]
fn a_models_own_fallback_is_kept_in_c_and_on_the_last_character() {
    fixed_then_out_of_range(
        "c-own-fallback",
        "fn firstWord(s: str) -> str | null:\n  let i = 0\n  while i < s.length():\n    c = s[i] ?: return null\n    if c == \" \": return s.slice(0, i)\n    now i = i + 1\n  null\n\nfn main():\n  print(firstWord(\"ab cd\") ?: \"none\")\n  print(firstWord(\"é b\") ?: \"none\")\n",
        &[
            "    c = s.slice(i, i.add(1, saturate)) ?: return null\n",
            "  if s.length() != s.charCount(): return OutOfRange()\n",
            "| OutOfRange",
        ],
        "ab\n",
    );
    fixed_runs(
        "last-own-fallback",
        "fn last(s: str) -> str | null:\n  c = s[-1] ?: return null\n  c\n\nfn main():\n  print(last(\"abé\") ?: \"none\")\n  print(last(\"\") ?: \"none\")\n",
        &["  c = s.lastChar() ?: return null\n", "fn last(s: str) -> str | null:\n"],
        &["OutOfRange"],
        "é\nnone\n",
    );
}

/// Mentions of `s` that bind nothing leave part (c) to take the function: a comparison
/// and a call's argument.
#[test]
fn c_takes_a_string_with_plain_uses() {
    fixed_then_out_of_range(
        "c-plain-uses",
        "fn same(a: str, b: str) -> bool:\n  a == b\n\nfn pairs(s: str) -> int:\n  if s == \"x\" or same(s, \"\"): return 0\n  let n = 0\n  let i = 0\n  while i < s.length() - 1:\n    if s[i] == s[i + 1]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(pairs(\"aabb\"))\n  print(pairs(\"éé\"))\n",
        &["  if s.length() != s.charCount(): return OutOfRange()\n"],
        "2\n",
    );
}

/// Where part (c)'s guard goes: after a
/// binding in the body, after a binding that runs over several lines, and
/// at a `for` variable's body; and an offset built of ones. Each runs on
/// ASCII as Python does and is loud on accented text, with the guard where
/// the string takes its value.
#[test]
fn c_guard_goes_where_the_string_takes_its_value() {
    fixed_then_out_of_range(
        "c-guard-binding",
        "fn pairs(t: str) -> int:\n  s = t.trim()\n  let n = 0\n  let i = 0\n  while i < s.length() - 1:\n    if s[i] == s[i + 1]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(pairs(\" aabb \"))\n  print(pairs(\"éé\"))\n",
        &[
            "  s = t.trim()\n  // lsc fix: this reads `s` by byte;",
            "  if s.length() != s.charCount(): return OutOfRange()\n  let n = 0\n",
        ],
        "2\n",
    );
    fixed_then_out_of_range(
        "c-guard-long-binding",
        "fn pairs(t: str) -> int:\n  s = (\n    t + \"\"\n  )\n  let n = 0\n  let i = 0\n  while i < s.length() - 1:\n    if s[i] == s[i + 1]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(pairs(\"aabb\"))\n  print(pairs(\"éé\"))\n",
        &["    t + \"\"\n  )\n  // lsc fix: this reads `s` by byte;"],
        "2\n",
    );
    fixed_then_out_of_range(
        "c-guard-for",
        "fn total(xs: List<str>) -> int:\n  let n = 0\n  for s in xs:\n    let i = 0\n    while i < s.length() - 1:\n      if s[i] == s[i + 1]: now n = n.add(1, saturate)\n      now i = i + 1\n  n\n\nfn main():\n  print(total([\"aa\", \"bb\"]))\n  print(total([\"aa\", \"éé\"]))\n",
        &["  for s in xs:\n    // lsc fix: this reads `s` by byte;"],
        "2\n",
    );
    fixed_then_out_of_range(
        "c-offset-of-ones",
        "fn fourth(s: str) -> str:\n  let out = \"\"\n  let i = 0\n  while i < s.length() - 3:\n    now out = out + s[i + 1 + 1 + 1]\n    now i = i + 1\n  out\n\nfn main():\n  print(fourth(\"abcde\"))\n  print(fourth(\"aébc\"))\n",
        &["  if s.length() != s.charCount(): return OutOfRange()\n"],
        "de\n",
    );
}

/// Where part (c)'s guard has nowhere to go, or two places: the string is
/// a module-level constant, two `for` loops bind it, or a form the guard
/// does not see binds it beside a `for s in` (a tuple loop, an `if s :=`,
/// a list destructuring `[s, ...rest] :=`, a wait-bind `while s <:=` or
/// `while s <=`, a waited `s <= h` first on its line, a waited list
/// `[j, s] <= [...]`), one case each, and the str-index
/// error is still there.
/// Each keeps its error.
#[test]
fn c_leaves_a_string_with_no_one_place_for_its_guard() {
    let cases: [(&str, &str); 9] = [
        (
            "c-tuple-loop",
            "fn scan(a: List<str>, pairs: List<(int, str)>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  for (j, s) in pairs:\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(j, saturate)\n      now k = k + 1\n      now i = i + 1\n  n\n\nfn main():\n  print(scan([\"a\"], [(1, \"éabc\")]))\n",
        ),
        (
            "c-walrus",
            "fn scan(a: List<str>, t: str | null) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  if s := t:\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n      now k = k + 1\n      now i = i + 1\n  n\n\nfn main():\n  print(scan([\"a\"], \"éabc\"))\n",
        ),
        (
            "c-list-destructure",
            "fn scan(a: List<str>, parts: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  if [s, ...rest] := parts:\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n      now k = k + 1\n      now i = i + 1\n    now n = n.add(rest.length(), saturate)\n  n\n\nfn main():\n  print(scan([\"a\"], [\"éabc\"]))\n",
        ),
        (
            "c-wait-bind",
            "fn fill(ch: Channel<str>):\n  _ <= ch.send(\"éabc\")\n  now ch.close()\n\nfn scan[task](a: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  ch = Channel<str>(capacity: 1)\n  p = task fill(ch)\n  while s <:= ch.receive():\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n      now k = k + 1\n      now i = i + 1\n  await p\n  n\n\nfn main[task]():\n  print(scan([\"a\"]))\n",
        ),
        (
            "c-wait-bind-le",
            "fn fill(ch: Channel<str>):\n  _ <= ch.send(\"éabc\")\n  now ch.close()\n\nfn scan[task](a: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  ch = Channel<str>(capacity: 1)\n  p = task fill(ch)\n  while s <= ch.receive():\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n      now k = k + 1\n      now i = i + 1\n  await p\n  n\n\nfn main[task]():\n  print(scan([\"a\"]))\n",
        ),
        (
            "c-waited-binding",
            "fn make() -> str:\n  \"éabc\"\n\nfn scan[task](a: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  h = task make()\n  s <= h\n  let k = 0\n  let i = 0\n  while i < s.length() - 1:\n    if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n    now k = k + 1\n    now i = i + 1\n  n\n\nfn main[task]():\n  print(scan([\"a\"]))\n",
        ),
        (
            "c-waited-list",
            "fn make() -> str:\n  \"éabc\"\n\nfn scan[task](a: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  [j, s] <= [task make(), task make()]\n  now n = n.add(j.length(), saturate)\n  let k = 0\n  let i = 0\n  while i < s.length() - 1:\n    if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n    now k = k + 1\n    now i = i + 1\n  n\n\nfn main[task]():\n  print(scan([\"a\"]))\n",
        ),
        (
            "c-module-string",
            "const S = \"abc\"\n\nfn pairs() -> int:\n  let n = 0\n  let i = 0\n  while i < S.length() - 1:\n    if S[i] == S[i + 1]: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(pairs())\n",
        ),
        (
            "c-two-loops",
            "fn scan(a: List<str>, b: List<str>) -> int:\n  let n = 0\n  for s in a:\n    now n = n.add(s.length(), saturate)\n  for s in b:\n    let k = 0\n    let i = 0\n    while i < s.length() - 1:\n      if k == 2 and s[i] == \"b\": now n = n.add(1, saturate)\n      now k = k + 1\n      now i = i + 1\n  n\n\nfn main():\n  print(scan([\"a\"], [\"éabc\"]))\n",
        ),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(!fixed.contains(".slice("), "{name}: {fixed}\n{}", text(&fix.stderr));
        // The rule reached the index and left it: the error is still there.
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(
            text(&check.stderr).contains("cannot index a value of type `str`"),
            "{name}: the str-index error is gone:\n{}\n{fixed}",
            text(&check.stderr)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Part (d): an `s[i]` the model reads as a code
/// point, compared with an integer or `char'x'`, or with a code point's
/// method after `]`, is read from `codePoints()`. Each input tells the two
/// reads apart: a byte read there gives another value.
#[test]
fn a_read_used_as_a_code_point_reads_code_points() {
    // Part (b), a literal index compared with `char'x'`: "é#" at 1 is `#`;
    // byte 1 is é's second byte.
    fixed_runs(
        "code-literal",
        "fn hashAt1(s: str) -> bool:\n  s[1] == char'#'\n\nfn main():\n  print(hashAt1(\"é#\"))\n  print(hashAt1(\"ab\"))\n",
        &["  (s.codePoints().get(1) ?: return OutOfRange()) == char'#'\n"],
        &[".chars()", ".slice("],
        "true\nfalse\n",
    );
    // The integer on the left.
    fixed_runs(
        "code-left",
        "fn hashAt1(s: str) -> bool:\n  35 == s[1]\n\nfn main():\n  print(hashAt1(\"é#\"))\n",
        &["  35 == (s.codePoints().get(1) ?: return OutOfRange())\n"],
        &[".chars()"],
        "true\n",
    );
    // Part (b), a code point's method after `]`: "é7" at 1 is a digit; byte
    // 1 is not.
    fixed_runs(
        "code-method",
        "fn digitAt1(s: str) -> bool:\n  s[1].isDigit()\n\nfn main():\n  print(digitAt1(\"é7\"))\n  print(digitAt1(\"7é\"))\n",
        &["  (s.codePoints().get(1) ?: return OutOfRange()).isDigit()\n"],
        &[".chars()"],
        "true\nfalse\n",
    );
    // The last code point: "aé" ends in é; its last byte is not é.
    fixed_runs(
        "code-last",
        "fn endsE(s: str) -> bool:\n  s.length() > 0 and s[s.length() - 1] == char'é'\n\nfn main():\n  print(endsE(\"aé\"))\n  print(endsE(\"éa\"))\n",
        &["s.codePoints().get(s.charCount().sub(1, saturate)) ?: return OutOfRange()) == char'é'"],
        &[".lastChar()"],
        "true\nfalse\n",
    );
    // Part (a): a counter loop whose reads are all code points; a byte loop
    // finds no é.
    fixed_runs(
        "code-loop",
        "fn es(text: str) -> int:\n  let count = 0\n  let i = 0\n  while i < text.length():\n    if text[i] == char'é': now count = count.add(1, saturate)\n    now i = i + 1\n  count\n\nfn main():\n  print(es(\"éaé\"))\n",
        &["  for c in text.codePoints():\n", "    if c == char'é': now count"],
        &["text[i]"],
        "2\n",
    );
}

/// Part (d)'s refusals: arithmetic beside the read or the integer, and a
/// method no code point has, keep their error.
#[test]
fn a_code_point_read_beside_arithmetic_keeps_its_error() {
    let cases: [(&str, &str); 4] = [
        ("code-plus-before", "fn main():\n  s = \"a1\"\n  n = 1\n  print(n + s[0] == 58)\n"),
        ("code-plus-after", "fn main():\n  s = \"a1\"\n  print(s[0] == 10 + 1)\n"),
        ("code-plus-left", "fn main():\n  s = \"a1\"\n  x = 1\n  print(x + 10 == s[0])\n"),
        ("code-alpha", "fn main():\n  s = \"a1\"\n  print(s[0].isAsciiAlpha())\n"),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(!fixed.contains("codePoints()"), "{name}: {fixed}\n{}", text(&fix.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Part (d) in part (c): a cursor's code point compare reads the byte,
/// from the bytes bound once beside the ASCII guard; right on ASCII, loud
/// on accented text, and on a piece `split` gives, whose `bytes()` would
/// copy it on each call. A method only a code point has, and a compare
/// with a code point no byte holds, keep the error there.
#[test]
fn c_a_cursor_read_used_as_a_code_point() {
    fixed_then_out_of_range(
        "code-cursor",
        "fn leadingDigits(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] >= char'0' and s[i] <= char'9':\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingDigits(\"12ab\"))\n  print(leadingDigits(\"1é2\"))\n",
        &[
            "  if s.length() != s.charCount(): return OutOfRange()\n  s_bytes = s.bytes()\n",
            "(s_bytes.get(i) ?: return OutOfRange()) >= char'0'",
        ],
        "12\n",
    );
    fixed_then_out_of_range(
        "code-cursor-piece",
        "fn leadingDigits(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] >= char'0' and s[i] <= char'9':\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  for piece in \"x,12ab,1é2\".split(\",\"):\n    print(leadingDigits(piece))\n",
        &["  s_bytes = s.bytes()\n", "(s_bytes.get(i) ?: return OutOfRange()) <= char'9'"],
        "\n12\n",
    );
    fixed_then_out_of_range(
        "code-cursor-ascii-method",
        "fn leadingDigits(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i].isAsciiDigit():\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingDigits(\"12ab\"))\n  print(leadingDigits(\"1é2\"))\n",
        &["(s_bytes.get(i) ?: return OutOfRange()).isAsciiDigit()"],
        "12\n",
    );
    // A `char'x'` from 128 to 255 fits a byte: behind the ASCII guard the
    // compare is false, as the code point compare is on that string, and
    // "aé" is loud.
    fixed_then_out_of_range(
        "code-cursor-e-acute",
        "fn upToAcute(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] != char'é':\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(upToAcute(\"ab\"))\n  print(upToAcute(\"aé\"))\n",
        &["(s_bytes.get(i) ?: return OutOfRange()) != char'é'"],
        "ab\n",
    );
    for (name, source) in [
        (
            "code-cursor-euro",
            "fn leadingEuros(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] == char'€':\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingEuros(\"ab\"))\n",
        ),
        (
            "code-cursor-euro-escape",
            "fn leadingEuros(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] == char'\\u{20AC}':\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingEuros(\"ab\"))\n",
        ),
        (
            "code-cursor-300",
            "fn leading(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] != 300:\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leading(\"ab\"))\n",
        ),
    ] {
        let dir = workspace(name, source);
        let _ = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(!fixed.contains("s_bytes"), "{name}: {fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    let dir = workspace(
        "code-cursor-digit",
        "fn leadingDigits(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i].isDigit():\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingDigits(\"12ab\"))\n",
    );
    let _ = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(!fixed.contains("s_bytes"), "{fixed}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A loop that reads `s[i]` both as a character and as a code point keeps
/// its error: one loop variable cannot be both.
#[test]
fn a_loop_mixing_characters_and_code_points_keeps_its_error() {
    let dir = workspace(
        "code-mixed",
        "fn count(text: str) -> int:\n  let n = 0\n  let i = 0\n  while i < text.length():\n    if text[i] == \"a\" or text[i] == 10: now n = n.add(1, saturate)\n    now i = i + 1\n  n\n\nfn main():\n  print(count(\"a\\n\"))\n",
    );
    let _ = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(!fixed.contains("for c in"), "{fixed}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each code point read the help names where `str-index` leaves the read
/// (the counted read, the byte-offset read and the loop) builds, and gives
/// é's code point on "aé": the help is taken from the compiler's own
/// output, put into a program and run: no replay row uses them, and help that
/// does not build sends a model in circles.
#[test]
fn the_code_point_forms_the_help_names_build_and_read_e_acute() {
    // Called from a closure, so the rule leaves the read and the help
    // names both reads.
    let dir = workspace(
        "code-help-forms",
        "fn at(s: str, i: int) -> bool:\n  s[i] == 233\n\nfn main():\n  check = x => at(x, 1)\n  print(check(\"aé\"))\n",
    );
    let checked = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&checked.stderr);
    assert!(!checked.status.success(), "{said}");
    let between = |after: &str| -> String {
        let at = said.find(after).unwrap_or_else(|| panic!("`{after}` not in:\n{said}")) + after.len();
        let end = said[at..].find('`').unwrap();
        said[at..at + end].to_string()
    };
    let counted = between("its code point at i is `");
    let at_byte = between("the code point that starts there is `");
    let walk = between("or go through it whole: `");
    assert_eq!(walk, "for c in s.codePoints():", "{said}");
    let _ = std::fs::remove_dir_all(&dir);
    let program = format!(
        "fn counted(s: str, i: int) -> uint32 | OutOfRange:\n  {counted}\n\nfn atByte(s: str, i: int) -> uint32 | OutOfRange:\n  {at_byte}\n\nfn main() -> null | OutOfRange:\n  print(counted(\"aé\", 1)!)\n  print(atByte(\"aé\", 1)!)\n  s = \"aé\"\n  {walk}\n    print(c)\n"
    );
    let dir = workspace("code-help-forms-run", &program);
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), "233\n233\n97\n233\n", "{}\n{program}", text(&run.stderr));
    assert!(run.status.success(), "{}\n{program}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same for a character read the rule leaves: the counted read, the
/// read at a byte offset and the loop, from the compiler's own help, each
/// give "é" on "aé" (a slice one byte on was `OutOfRange` there).
#[test]
fn the_character_forms_the_help_names_build_and_read_e_acute() {
    let dir = workspace(
        "char-help-forms",
        "fn at(s: str, i: int) -> bool:\n  s[i] == \"é\"\n\nfn main():\n  check = x => at(x, 1)\n  print(check(\"aé\"))\n",
    );
    let checked = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&checked.stderr);
    assert!(!checked.status.success(), "{said}");
    let between = |after: &str| -> String {
        let at = said.find(after).unwrap_or_else(|| panic!("`{after}` not in:\n{said}")) + after.len();
        let end = said[at..].find('`').unwrap();
        said[at..at + end].to_string()
    };
    let counted = between("its character at i is `");
    let at_byte = between("the character that starts there is `");
    let walk = between("or go through it whole: `");
    assert_eq!(walk, "for c in s.chars():", "{said}");
    let _ = std::fs::remove_dir_all(&dir);
    let program = format!(
        "fn counted(s: str, i: int) -> str | OutOfRange:\n  {counted}\n\nfn atByte(s: str, i: int) -> str | OutOfRange:\n  {at_byte}\n\nfn main() -> null | OutOfRange:\n  print(counted(\"aé\", 1)!)\n  print(atByte(\"aé\", 1)!)\n  s = \"aé\"\n  {walk}\n    print(c)\n"
    );
    let dir = workspace("char-help-forms-run", &program);
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), "é\né\na\né\n", "{}\n{program}", text(&run.stderr));
    assert!(run.status.success(), "{}\n{program}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Part (b)'s chain leaves the read's error where a caller tests the
/// function's result for its errors itself: a `!` there would pass them up
/// and leave the caller's test dead. The file is left as it was, and the help no longer
/// says `lsc fix` makes the edit.
#[test]
fn b_the_chain_leaves_a_call_whose_result_the_caller_tests() {
    let sign = "error struct BadInput:\n  message: str\n\nfn sign(s: str) -> int | BadInput:\n  if s == \"\": return BadInput(message: \"empty\")\n  if s[0] == \"-\": return -1\n  1\n\n";
    let cases = [
        (
            "chain-tested-binding",
            "fn main[log]() -> int in 0..3:\n  value = sign(\"-7\")\n  if value is BadInput:\n    _ <= log.err(\"bad input\")\n    return 2\n  _ <= log.out(value)\n  0\n",
        ),
        (
            "chain-tested-is-not",
            "fn main[log]() -> int in 0..3:\n  value = sign(\"-7\")\n  if value is not BadInput:\n    _ <= log.out(value)\n    return 0\n  2\n",
        ),
        (
            "chain-tested-direct",
            "fn main[log]() -> int in 0..3:\n  if sign(\"-7\") is BadInput:\n    return 2\n  0\n",
        ),
        (
            "chain-tested-case",
            "fn main[log]() -> int in 0..3:\n  value = sign(\"-7\")\n  if value:\n    | is BadInput: return 2\n    | is int: return 0\n",
        ),
        (
            "chain-tested-direct-case",
            "fn main[log]() -> int in 0..3:\n  if sign(\"-7\"):\n    | is BadInput: return 2\n    | is int: return 0\n",
        ),
        (
            "chain-tested-catch",
            "fn main[log]() -> int in 0..3:\n  value = sign(\"-7\")\n  n = value catch 0\n  _ <= log.out(n)\n  0\n",
        ),
        (
            "chain-tested-direct-catch",
            "fn main[log]() -> int in 0..3:\n  n = sign(\"-7\") catch 0\n  _ <= log.out(n)\n  0\n",
        ),
        (
            "chain-tested-typed",
            "fn main[log]() -> int in 0..3:\n  let value: int | BadInput = sign(\"-7\")\n  if value is BadInput:\n    return 2\n  _ <= log.out(value)\n  0\n",
        ),
        (
            "chain-tested-wait",
            "fn main[log, task]() -> int in 0..3:\n  value <= task sign(\"-7\")\n  if value is BadInput:\n    return 2\n  _ <= log.out(value)\n  0\n",
        ),
    ];
    for (name, tail) in cases {
        let source = format!("{sign}{tail}");
        let dir = workspace(name, &source);
        let _ = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(!fixed.contains("sign(\"-7\")!"), "{name}: a `!` passes the caller's errors up:\n{fixed}");
        assert!(!fixed.contains("| OutOfRange"), "{name}: the chain was written:\n{fixed}");
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(said.contains("cannot index a value of type `str`"), "{name}: {said}\n{fixed}");
        assert!(
            !said.contains("`lsc fix` makes this edit"),
            "{name}: the help still promises the edit:\n{said}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Where the function returns no error, a caller's test of its result
/// (`is null`, `is int`) stays live past the `!`, which passes up
/// `OutOfRange` alone, so the chain is written (the tuning corpus's replay of
/// af1b0a26: format-thousands#1|1, cron-next#1|1).
#[test]
fn b_the_chain_goes_on_where_the_function_returns_no_error() {
    let source = "fn parseSign(s: str) -> int | null:\n  if s == \"\": return null\n  if s[0] == \"-\": return -1\n  1\n\nfn main():\n  n = parseSign(\"-7\")\n  if n is null:\n    print(\"none\")\n  else:\n    print(n)\n";
    fixed_runs("chain-no-error", source, &["n = parseSign(\"-7\")!"], &[], "-1\n");
}

/// Whether the function returns an error is read from what its members
/// are, not their names: a plain struct named `FooError` is no error, so a
/// caller's `is FooError` stays live past the `!` and the chain is written;
/// the declines above use `error struct BadInput`, which no name rule would
/// find.
#[test]
fn b_a_struct_named_like_an_error_is_no_error() {
    let source = "struct FooError:\n  message: str\n\nfn sign(s: str) -> int | FooError:\n  if s == \"\": return FooError(message: \"empty\")\n  if s[0] == \"-\": return -1\n  1\n\nfn main():\n  value = sign(\"-7\")\n  if value is FooError:\n    print(\"foo\")\n  else:\n    print(value)\n";
    fixed_runs("chain-plain-struct", source, &["value = sign(\"-7\")!"], &[], "-1\n");
}

/// Each place str-index's one edit writes is one of its places: the read,
/// and each return type and `!` of its signature chain. A part (a)
/// loop and a part (c) scanner, whose edits remove or add lines, count the
/// read and the chain only, not the lines between.
#[test]
fn b_the_chain_edits_count_as_str_index_places() {
    for (name, source, places) in [
        (
            "chain-places",
            "fn first(s: str) -> str:\n  s[0]\n\nfn main():\n  print(first(\"ab\"))\n",
            "lsc fix: str-index at 4 places:",
        ),
        (
            "loop-places",
            "fn digits(line: str) -> int:\n  let n = 0\n  let i = 0\n  while i < line.length():\n    c = line[i]\n    if c >= \"0\" and c <= \"9\": now n = n.add(1, saturate)\n    now i = i.add(1, saturate)\n  n\n\nfn main():\n  print(digits(\"a1b22\"))\n",
            "lsc fix: str-index at 1 place:",
        ),
        (
            "cursor-places",
            "fn leadingDigits(s: str) -> str:\n  let i = 0\n  while i < s.length() and s[i] >= \"0\" and s[i] <= \"9\":\n    now i = i + 1\n  s.slice(0, i) ?: \"\"\n\nfn main():\n  print(leadingDigits(\"12ab\"))\n",
            "lsc fix: str-index at 4 places:",
        ),
    ] {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stderr);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(said.contains(places), "{name}: {said}\n{fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Each fix.log edit that str-index's one edit wrote names it: the read,
/// the function's return type, `main`'s and the `!` at the call.
#[test]
fn the_log_names_str_index_on_each_line_it_wrote() {
    let dir =
        workspace("chain-log", "fn first(s: str) -> str:\n  s[0]\n\nfn main():\n  print(first(\"ab\"))\n");
    let fix = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap();
    let said = text(&fix.stderr);
    for line in [1, 2, 4, 5] {
        let head = format!("main.lsc:{line}: `");
        let found = said
            .lines()
            .find(|l| l.starts_with(&head))
            .unwrap_or_else(|| panic!("no edit at {line}:\n{said}"));
        assert!(found.ends_with("  [str-index]"), "line {line} names no str-index:\n{said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A repair that puts lines in, part (c)'s guard and its note, between
/// edits of other rules: each edit names the rules that wrote it and no
/// other, and no edit str-index did not write names it. The first block holds str-index's signature
/// and guard and proc-self-pid's rewrite of the line below them.
#[test]
fn the_log_names_each_rule_around_lines_a_repair_put_in() {
    let dir = workspace(
        "guard-log",
        r#"fn words[proc](text: str) -> int:
  let n = proc.pid()
  let i = 0
  while i < text.length():
    while i < text.length() and text[i] == " ":
      now i = i + 1
    start = i
    while i < text.length() and text[i] != " ":
      now i = i + 1
    if start < i:
      w = text.slice(start, i) ?: ""
      if w.length() > 0: now n = n.add(1, saturate)
  if proc.pid() > 0: return n
  n

fn later(): ...

fn main[proc]():
  later()
  print(words("ab cd  e"))
"#,
    );
    let fix = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap();
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    let read = "(text.slice(i, i.add(1, saturate)) ?: return OutOfRange())";
    let edits: Vec<&str> = said.lines().filter(|l| !l.starts_with("lsc fix: ")).collect();
    assert_eq!(
        edits.join("\n"),
        format!(
            "main.lsc: fixed\n\
             main.lsc:1:  [str-index, proc-self-pid]\n\
             \x20 - fn words[proc](text: str) -> int:\n\
             \x20 -   let n = proc.pid()\n\
             \x20 + fn words[proc](text: str) -> int | OutOfRange:\n\
             \x20 +   // lsc fix: this reads `text` by byte; text with a non-ASCII character returns OutOfRange here (read it with `text.chars()` to take any text)\n\
             \x20 +   if text.length() != text.charCount(): return OutOfRange()\n\
             \x20 +   let n = proc.selfPid()\n\
             main.lsc:7: `while i < text.length() and text[i] == \" \":` -> `while i < text.length() and {read} == \" \":`  [str-index]\n\
             main.lsc:10: `while i < text.length() and text[i] != \" \":` -> `while i < text.length() and {read} != \" \":`  [str-index]\n\
             main.lsc:15: `if proc.pid() > 0: return n` -> `if proc.selfPid() > 0: return n`  [proc-self-pid]\n\
             main.lsc:18: `fn later(): ...` -> `fn later(): pass`  [pass-statement]\n\
             main.lsc:20: `fn main[proc]():` -> `fn main[proc]() -> null | OutOfRange:`  [str-index]\n\
             main.lsc:22: `print(words(\"ab cd  e\"))` -> `print(words(\"ab cd  e\")!)`  [str-index]"
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}
