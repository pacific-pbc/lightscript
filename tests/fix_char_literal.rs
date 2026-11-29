//! A one-character `'x'`, which the lexer refuses: `lsc fix` writes it as
//! `"x"` (`single-quote-strings`), and where the checker then finds an
//! integer there, "expected `uint8`, found `str`", as `char'x'`
//! (`char-literals`, compiler/lsc2/fix_char_literal.lsc). A tuning run's 170
//! replay rows of these at lsc-3b079823 held 1,432 literals, every one
//! whose use the text showed a `str`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_char_literal")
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

/// Each case: its source, the lines `lsc fix` leaves, and what the fixed
/// program prints under `lsc run --dev`.
#[test]
fn lsc_fix_writes_a_one_character_quote_as_its_type_wants() {
    let cases: [(&str, &str, &[&str], &str); 9] = [
        // A binary `-`'s right operand, after each operand end the rule
        // reads (fix_char_literal.lsc, `fxCharBinaryLeft`), and with a `+`
        // or a comparison after it.
        (
            "minus-index-left",
            "fn main():\n  b = \"42\".bytes()\n  if b.length() > 0: print(int(b[0]) - \"0\")\n",
            &["  if b.length() > 0: print(int(b[0]) - char'0')"],
            "4\n",
        ),
        (
            "minus-then-plus",
            "fn main():\n  for c in \"7\".bytes():\n    print(int(c) - \"0\" + 1)\n",
            &["    print(int(c) - char'0' + 1)"],
            "8\n",
        ),
        (
            "minus-then-compared",
            "fn main():\n  for c in \"7x\".bytes():\n    if int(c) - \"0\" < 10: print(\"digit\")\n",
            &["    if int(c) - char'0' < 10: print(\"digit\")"],
            "digit\n",
        ),
        (
            "minus-bound-name",
            "fn main():\n  b = \"9\".bytes()\n  if b.length() > 0:\n    c = int(b[0])\n    print(c - \"0\")\n",
            &["    print(c - char'0')"],
            "9\n",
        ),
        (
            "digit-value",
            "fn main():\n  let n = 0\n  for c in \"27\".bytes():\n    if c >= '0' and c <= '9': now n = n.mul(10, saturate).add(int(c - '0'), saturate)\n  print(n)\n",
            &[
                "    if c >= char'0' and c <= char'9': now n = n.mul(10, saturate).add(int(c - char'0'), saturate)",
            ],
            "27\n",
        ),
        (
            "str-from-chars",
            "fn main():\n  let n = 0\n  for c in \"a b\".chars():\n    if c == ' ': now n = n.add(1, saturate)\n  print(n)\n",
            &["    if c == \" \": now n = n.add(1, saturate)"],
            "1\n",
        ),
        (
            "byte",
            "fn main():\n  let n = 0\n  for c in \"a1\".bytes():\n    if c == '1': now n = n.add(1, saturate)\n  print(n)\n",
            &["    if c == char'1': now n = n.add(1, saturate)"],
            "1\n",
        ),
        (
            "byte-range",
            "fn main():\n  let n = 0\n  for c in \"a17\".bytes():\n    if c >= '0' and c <= '9': now n = n.add(1, saturate)\n  print(n)\n",
            &["    if c >= char'0' and c <= char'9': now n = n.add(1, saturate)"],
            "2\n",
        ),
        (
            "escape-str",
            "fn main():\n  print(\"a\\nb\".split('\\n').length())\n",
            &["  print(\"a\\nb\".split(\"\\n\").length())"],
            "2\n",
        ),
    ];
    for (name, source, lines, out) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(fix.status.success(), "{name}: lsc fix failed:\n{}\n{fixed}", text(&fix.stderr));
        for line in lines {
            assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
        }
        let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert_eq!(text(&run.stdout), out, "{name}: {}\n{fixed}", text(&run.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Anywhere but a comparison's whole operand or a binary `-`'s right
/// operand, a one-character string where an integer goes keeps its error,
/// as written in double quotes or written so by `single-quote-strings`:
/// the author's type may be wrong, and `char'7'`
/// would build with 55. `n + ','` is
/// a string join in another language's way.
#[test]
fn lsc_fix_leaves_a_one_character_string_it_does_not_write() {
    let cases: [(&str, &str, &str); 20] = [
        // A sign, not a subtraction: after `=`, a comma, a `(` or `return`.
        ("sign", "fn main():\n  y: int = -\"1\"\n  print(y)\n", "-\"1\""),
        (
            "sign-after-comma",
            "fn sub(a: int, b: int) -> int:\n  a.sub(b, saturate)\n\nfn main():\n  print(sub(1, -\"1\"))\n",
            "sub(1, -\"1\")",
        ),
        ("sign-after-paren", "fn main():\n  y: int = (-\"1\")\n  print(y)\n", "(-\"1\")"),
        (
            "sign-after-return",
            "fn one() -> int:\n  return -\"1\"\n\nfn main():\n  print(one())\n",
            "return -\"1\"",
        ),
        // A `-` whose left is not visibly a byte or a code point
        // (the language lead's call): a counter, an `int` parameter, a
        // call's result; JavaScript's `n - "1"` means `n - 1`.
        ("minus-counter", "fn main():\n  let n = 5\n  print(n - \"1\")\n", "n - \"1\""),
        (
            "minus-parameter",
            "fn digit(c: int) -> int:\n  c - \"0\"\n\nfn main():\n  print(digit(55))\n",
            "c - \"0\"",
        ),
        // A name bound once from a byte and once from a counter, a
        // rebinding, a one-line `for` head, and a byte inside a sum.
        (
            "minus-mixed",
            "fn main():\n  b = \"7\".bytes()\n  if b.length() > 0:\n    c = int(b[0])\n    print(c - \"0\")\n  c = 3\n  print(c - \"1\")\n",
            "c - \"0\"",
        ),
        (
            "minus-rebound",
            "fn main():\n  b = \"7\".bytes()\n  if b.length() > 0:\n    let c = int(b[0])\n    now c = 3\n    print(c - \"0\")\n",
            "c - \"0\"",
        ),
        (
            "minus-one-line-for",
            "fn main():\n  for c in \"7\".bytes(): print(int(c) - \"0\")\n",
            "int(c) - \"0\"",
        ),
        (
            "minus-sum-binding",
            "fn main():\n  b = \"7\".bytes()\n  let n = 1\n  if b.length() > 0:\n    c = n + int(b[0])\n    print(c - \"0\")\n",
            "c - \"0\"",
        ),
        (
            "minus-call",
            "fn code(c: uint8) -> int:\n  int(c)\n\nfn main():\n  for c in \"7\".bytes():\n    print(code(c) - \"0\")\n",
            "code(c) - \"0\"",
        ),
        // A `-`'s right operand that a tighter `*` holds.
        (
            "minus-times",
            "fn main():\n  for c in \"7\".bytes():\n    print(int(c) - \"0\" * 2)\n",
            "int(c) - \"0\"",
        ),
        // A call's argument, with no comparison.
        (
            "argument",
            "fn twice(n: int) -> int:\n  n.mul(2, saturate)\n\nfn main():\n  print(twice(\"1\"))\n",
            "twice(\"1\")",
        ),
        ("assigned", "fn main():\n  y: int = \"7\"\n  print(y)\n", "  y: int = \"7\"\n"),
        ("plus-compared", "fn main():\n  let n = 3\n  m = 47\n  print(n + \",\" == m)\n", "n + \",\" == m"),
        // `str-repeat` writes `"1" * 2` as `"1".repeat(2)`; the literal still keeps its error.
        ("compared-times", "fn main():\n  m = 98\n  print(m == \"1\" * 2)\n", "m == \"1\""),
        ("returned", "fn one() -> int:\n  \"1\"\n\nfn main():\n  print(one())\n", "  \"1\"\n"),
        ("add-call", "fn main():\n  let n = 3\n  print(n.add(\",\", saturate))\n", "n.add(\",\", saturate)"),
        ("plus", "fn main():\n  let n = 3\n  print(n + ',')\n", "  print(n + \",\")\n"),
        ("list", "fn main():\n  xs: List<int> = [\"0\"]\n  print(xs.length())\n", "[\"0\"]"),
    ];
    for (name, source, kept) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(!fixed.contains("char'"), "{name}: {fixed}\n{}", text(&fix.stderr));
        assert!(fixed.contains(kept), "{name}: `{kept}` not in:\n{fixed}\n{}", text(&fix.stderr));
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(!check.status.success(), "{name}: {fixed}\n{}", text(&check.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The escapes `char'...'` needs: a quote and a backslash compared with a
/// byte, and a third literal, each in
/// its own function. The check stops at its first such error, so each takes
/// a round (fix_repairs.lsc, `char-literals`); all three are written.
#[test]
fn lsc_fix_writes_escaped_char_literals() {
    let source = "fn quote(c: uint8) -> bool:\n  c == '\\''\n\nfn slash(c: uint8) -> bool:\n  c == '\\\\'\n\nfn dot(c: uint8) -> bool:\n  c == '.'\n\nfn main():\n  let n = 0\n  for c in \"a'b\\\\c.\".bytes():\n    if quote(c) or slash(c) or dot(c): now n = n.add(1, saturate)\n  print(n)\n";
    let dir = workspace("escapes", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{fixed}\n{said}");
    for line in ["  c == char'\\''\n", "  c == char'\\\\'\n", "  c == char'.'\n"] {
        assert!(fixed.contains(line), "`{line}` not in:\n{fixed}");
    }
    assert!(said.contains("char-literals at 3 places"), "{said}");
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), "3\n", "{}\n{fixed}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where the rule leaves `n - "1"`, the help shows both reads, the number
/// and the code point (the language lead's call).
#[test]
fn a_minus_left_unwritten_shows_both_reads() {
    let dir = workspace("both-reads", "fn main():\n  let n = 5\n  print(n - \"1\")\n");
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(stderr.contains("write `n - 1`"), "{stderr}");
    assert!(stderr.contains("`n - char'1'`"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lefts the rule takes that a run can't show (a `uint8` subtraction needs
/// a bound to prove): `.codePoints()`, a `Bytes` parameter and `b[i]`.
/// Each is written. (`s.bytes()[0]`
/// stops the check at its bound before this error; its `.bytes()` branch
/// is the one `for c in s.bytes()` takes above.)
#[test]
fn lsc_fix_writes_a_minus_after_each_byte_left() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "code-points",
            "fn main():\n  for c in \"7\".codePoints():\n    print(int(c) - \"0\")\n",
            "    print(int(c) - char'0')",
        ),
        (
            "bytes-parameter",
            "fn first(b: Bytes) -> int:\n  if b.length() > 0: return int(b[0]) - \"0\"\n  0\n\nfn main():\n  print(first(\"7\".bytes()))\n",
            "return int(b[0]) - char'0'",
        ),
        ("bytes-index", "fn main():\n  b = \"7\".bytes()\n  print(b[0] - \"0\")\n", "print(b[0] - char'0')"),
    ];
    for (name, source, line) in cases {
        let dir = workspace(name, source);
        let _ = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The both-reads help's other branches: a character that is no digit,
/// and a left with no name (`n`, said so).
#[test]
fn a_minus_help_names_its_left() {
    let dir = workspace("help-letter", "fn main():\n  let n = 5\n  print(n - \"a\")\n");
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(
        stderr.contains("where `n` is a byte or a code point, the character's code point is `n - char'a'`"),
        "{stderr}"
    );
    assert!(!stderr.contains("to subtract the number"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
    let dir = workspace("help-call", "fn five() -> int:\n  5\n\nfn main():\n  print(five() - \"1\")\n");
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(stderr.contains("write `n - 1`, with `n` the left operand"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
