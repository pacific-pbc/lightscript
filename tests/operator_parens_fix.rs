//! Toe-stub survey round 3 (Nov 23), family 5: a line that starts with a
//! binary operator, as `+` or `and`, under an expression outside brackets
//! is the error "unexpected indent", whose help says to put the expression
//! in parentheses. `lsc fix` now makes that edit (rule `operator-parens`):
//! from the expression's first token on its head line (after its `=`, or
//! after `return`) to the end of its last continuation line. The help
//! promises the edit only where the wrapped program parses past the line,
//! and the fixed program checks clean. A line that is only indented too
//! far, an operator line under an `if` head, and an operator line under a
//! head the rule refuses (an open bracket, a bare `return`, a keyword that
//! assigns nothing, a wait statement) keep their error and their text.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("operator-parens-fix")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn run(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    Command::new(compiler).args(args).arg("main.lsc").current_dir(directory).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

/// One program, the program `lsc fix` writes, the help line that
/// promises the edit, and what the fixed program prints.
struct Case {
    name: &'static str,
    main: &'static str,
    fixed: &'static str,
    promise: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    // A function's value, a string with `+` lines under it (a private
    // tool's usage text).
    Case {
        name: "usage-text",
        main: "fn usage() -> str:\n  \"usage: x\"\n    + \" --a <n>\"\n    + \" --b <n>\"\n\nfn main():\n  print(usage())\n",
        fixed: "fn usage() -> str:\n  (\"usage: x\"\n    + \" --a <n>\"\n    + \" --b <n>\")\n\nfn main():\n  print(usage())\n",
        promise: "help: `lsc fix` makes this edit: it puts the expression from line 2 to line 4 in parentheses",
        prints: "usage: x --a <n> --b <n>",
    },
    // An `if` arm's value, then `else` (a release tool's main.lsc).
    Case {
        name: "if-arm",
        main: "fn said(on: bool, way: str) -> str:\n  msg = if on:\n    \"held, \"\n      + way\n  else:\n    \"off\"\n  msg\n\nfn main():\n  print(said(true, \"back\"))\n",
        fixed: "fn said(on: bool, way: str) -> str:\n  msg = if on:\n    (\"held, \"\n      + way)\n  else:\n    \"off\"\n  msg\n\nfn main():\n  print(said(true, \"back\"))\n",
        promise: "help: `lsc fix` makes this edit: it puts the expression from line 3 to line 4 in parentheses",
        prints: "held, back",
    },
    // An assignment: the parentheses start after its `=`.
    Case {
        name: "assignment",
        main: "fn seat(name: str) -> str:\n  x = name\n    + \"'s seat\"\n  x\n\nfn main():\n  print(seat(\"qr\"))\n",
        fixed: "fn seat(name: str) -> str:\n  x = (name\n    + \"'s seat\")\n  x\n\nfn main():\n  print(seat(\"qr\"))\n",
        promise: "help: `lsc fix` makes this edit: it puts the expression from line 2 to line 3 in parentheses",
        prints: "qr's seat",
    },
    // `return`, and an `and` line.
    Case {
        name: "return-and",
        main: "fn both(a: int, b: int) -> bool:\n  return a > 0\n    and b > 0\n\nfn main():\n  print(both(1, 2))\n",
        fixed: "fn both(a: int, b: int) -> bool:\n  return (a > 0\n    and b > 0)\n\nfn main():\n  print(both(1, 2))\n",
        promise: "help: `lsc fix` makes this edit: it puts the expression from line 2 to line 3 in parentheses",
        prints: "true",
    },
    // `return` with a `<=`, a comparison there, not a wait.
    Case {
        name: "return-compare",
        main: "fn inRange(a: int, b: int) -> bool:\n  return a <= b\n    and b <= 9\n\nfn main():\n  print(inRange(1, 2))\n",
        fixed: "fn inRange(a: int, b: int) -> bool:\n  return (a <= b\n    and b <= 9)\n\nfn main():\n  print(inRange(1, 2))\n",
        promise: "help: `lsc fix` makes this edit: it puts the expression from line 2 to line 3 in parentheses",
        prints: "true",
    },
];

#[test]
fn lsc_fix_puts_an_operator_continuation_in_parentheses() {
    let compiler = Path::new(lsc_test_compiler::path());
    for case in CASES {
        let directory = project(case.name, case.main);
        let checked = run(compiler, &directory, &["check", "--dev"]);
        let said = text(&checked);
        assert!(!checked.status.success(), "{}: check passed:\n{said}", case.name);
        assert!(said.contains("error: unexpected indent"), "{}:\n{said}", case.name);
        assert!(said.lines().any(|l| l.trim() == case.promise), "{}: no promise in:\n{said}", case.name);
        assert!(said.contains("repairs this error"), "{}: no repair line in:\n{said}", case.name);
        let fixed = run(compiler, &directory, &["fix"]);
        assert!(fixed.status.success(), "{}: fix failed:\n{}", case.name, text(&fixed));
        assert!(text(&fixed).contains("operator-parens"), "{}:\n{}", case.name, text(&fixed));
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        assert_eq!(written, case.fixed, "{}", case.name);
        let ran = run(compiler, &directory, &["run", "--dev"]);
        assert!(ran.status.success(), "{}: run failed:\n{}", case.name, text(&ran));
        assert_eq!(String::from_utf8_lossy(&ran.stdout).trim_end(), case.prints, "{}", case.name);
    }
}

/// Lines the rule leaves: a line only indented too far and an `and` line
/// under an `if` head, which never reach the operator-line error; and,
/// which do reach it, an operator line under a
/// head line that leaves a bracket open, under a bare `return`, under a
/// keyword head that assigns nothing (`break`), and under a wait statement,
/// which parentheses would turn into a comparison. Each keeps its error
/// with no promise, and `lsc fix` leaves the text.
#[test]
fn lsc_fix_leaves_other_indents_alone() {
    let compiler = Path::new(lsc_test_compiler::path());
    let cases = [
        (
            "too-far",
            "fn f() -> List<bool>:\n  let mut r: List<bool> = []\n  now r = []\n    now r = [true]\n  r\n\nfn main():\n  print(f().length())\n",
        ),
        (
            "if-head",
            "fn f(a: int, b: int) -> int:\n  if a > 0\n    and b > 0:\n    return 1\n  0\n\nfn main():\n  print(f(1, 2))\n",
        ),
        (
            "open-bracket",
            "fn f() -> List<int>:\n  xs = [1,\n    2]\n    + [3]\n  xs\n\nfn main():\n  print(f().length())\n",
        ),
        ("bare-return", "fn f() -> int:\n  return\n    + 1\n\nfn main():\n  print(f())\n"),
        (
            "keyword-head",
            "fn f(xs: List<int>) -> int:\n  for x in xs:\n    break\n      + 1\n  0\n\nfn main():\n  print(f([1]))\n",
        ),
        (
            "wait-statement",
            "fn g[stdio]() -> null:\n  _ <= stdio.output.write(\"a\".bytes())\n    + 1\n  null\n\nfn main[stdio]():\n  _ <= g()\n",
        ),
    ];
    for (name, main) in cases {
        let directory = project(name, main);
        let checked = run(compiler, &directory, &["check", "--dev"]);
        let said = text(&checked);
        assert!(!checked.status.success(), "{name}: check passed:\n{said}");
        assert!(!said.contains("`lsc fix` makes this edit: it puts"), "{name}:\n{said}");
        assert!(!said.contains("repairs this error"), "{name}:\n{said}");
        let _ = run(compiler, &directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        assert_eq!(written, main, "{name}");
    }
}
