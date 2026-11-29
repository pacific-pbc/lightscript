//! Tooling survey item 1 (Nov 21): a line of a list or a call's
//! arguments that starts with `[` or `(` under an item is the error "this
//! line could continue the item above or start a new one". Its first help
//! now quotes both lines and names the bracket that holds them, and where
//! the line is the next item, `lsc fix` ends the line above with `,`
//! (rule `item-comma`), so the fixed program checks clean and needs no
//! more fixing. In a collection `for` arm, which takes one expression, and
//! for a line that starts with `-`, the edit stays the writer's: `lsc fix`
//! leaves the text.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The functions before each case's `main`.
const HEADER: &str = "fn grow(mut xs: List<int>, more: List<int>) -> int:\n  for m in more: now xs.push(m)\n  xs.length()\n\nfn pair(a: List<int>, b: List<int>) -> int:\n  a.length().add(b.length(), saturate)\n\n";

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("item-comma-fix")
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

/// One program: `main` after `HEADER`, the `main` `lsc fix` writes, the
/// help line that quotes the lines, and what the fixed program prints.
struct Case {
    name: &'static str,
    main: &'static str,
    fixed: &'static str,
    quoted: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    // A `mut` argument, then a list: the survey's first example's shape.
    Case {
        name: "mut-argument",
        main: "fn main[log]():\n  let mut ys = [1]\n  total = grow(\n    mut ys\n    [3, 4]\n  )\n  print(total)\n",
        fixed: "fn main[log]():\n  let mut ys = [1]\n  total = grow(\n    mut ys,\n    [3, 4]\n  )\n  print(total)\n",
        quoted: "help: inside the `(` on line 10, line 11, `mut ys`, ends an item, and line 12, `[3, 4]`, starts with `[`",
        prints: "3",
    },
    // A comment after the item: the comma goes after the item, before it.
    Case {
        name: "comment-after",
        main: "fn main[log]():\n  let mut ys = [1]\n  total = grow(\n    mut ys // the list\n    [3]\n  )\n  print(total)\n",
        fixed: "fn main[log]():\n  let mut ys = [1]\n  total = grow(\n    mut ys, // the list\n    [3]\n  )\n  print(total)\n",
        quoted: "help: inside the `(` on line 10, line 11, `mut ys`, ends an item, and line 12, `[3]`, starts with `[`",
        prints: "2",
    },
    // A Map's pairs, the item above ending in an f-string: the comma goes
    // after its closing quote, never inside its `${...}`.
    Case {
        name: "map-f-string",
        main: "fn main[log]():\n  x = 7\n  m = Map<int, str>(\n    (1): f'${x}'\n    (2): \"y\"\n  )\n  print(m.get(1) ?: \"\")\n",
        fixed: "fn main[log]():\n  x = 7\n  m = Map<int, str>(\n    (1): f'${x}',\n    (2): \"y\"\n  )\n  print(m.get(1) ?: \"\")\n",
        quoted: "help: inside the `(` on line 10, line 11, `(1): f'${x}'`, ends an item, and line 12, `(2): \"y\"`, starts with `(`",
        prints: "7",
    },
    // Two in one call: one run of `lsc fix` adds both commas.
    Case {
        name: "two",
        main: "fn main[log]():\n  let mut ys = [1]\n  let mut zs = [2]\n  a = grow(\n    mut ys\n    [3]\n  )\n  b = grow(\n    mut zs\n    [4, 5]\n  )\n  print(pair([a], [b]))\n",
        fixed: "fn main[log]():\n  let mut ys = [1]\n  let mut zs = [2]\n  a = grow(\n    mut ys,\n    [3]\n  )\n  b = grow(\n    mut zs,\n    [4, 5]\n  )\n  print(pair([a], [b]))\n",
        quoted: "help: inside the `(` on line 11, line 12, `mut ys`, ends an item, and line 13, `[3]`, starts with `[`",
        prints: "2",
    },
];

/// Each case is the error with its quoting help and the `lsc fix` help;
/// `lsc fix` writes the commas under rule `item-comma`; the result prints
/// what it should and needs no more fixing.
#[test]
fn lsc_fix_ends_the_line_above_with_a_comma() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, &format!("{HEADER}{}", case.main));
        let check = run(lsc, &directory, &["check", "--dev"]);
        let said = text(&check);
        if check.status.success()
            || !said.contains("error: this line could continue the item above or start a new one")
            || !said.contains(case.quoted)
            || !said.contains("help: `lsc fix` makes the new-item edit")
        {
            failures.push(format!("{}: `lsc check` exited {:?}:\n{said}", case.name, check.status.code()));
            continue;
        }
        let fix = run(lsc, &directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        let want = format!("{HEADER}{}", case.fixed);
        if !fix.status.success() || written != want || !text(&fix).contains("item-comma") {
            failures.push(format!(
                "{}: `lsc fix` exited {:?} and wrote\n{written}\nnot\n{want}\n{}",
                case.name,
                fix.status.code(),
                text(&fix)
            ));
            continue;
        }
        let ran = run(lsc, &directory, &["run", "--dev"]);
        if !ran.status.success() || String::from_utf8_lossy(&ran.stdout).trim_end() != case.prints {
            failures.push(format!(
                "{}: the fixed program exited {:?} and printed {:?}, not {:?}\n{}",
                case.name,
                ran.status.code(),
                String::from_utf8_lossy(&ran.stdout),
                case.prints,
                String::from_utf8_lossy(&ran.stderr)
            ));
        }
        let again = run(lsc, &directory, &["fix", "--check"]);
        if !again.status.success() {
            failures.push(format!(
                "{}: a second `lsc fix --check` exited {:?}",
                case.name,
                again.status.code()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The parameter-list shapes of tests/errors, where a comma would put a
/// `(` or `[` where a parameter's name goes: the error names no `lsc fix`
/// edit, since the parser's try of the comma fails at the same place, and
/// `lsc fix` leaves the file and fails.
#[test]
fn lsc_fix_leaves_parameter_lists() {
    let lsc = Path::new(lsc_test_compiler::path());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/errors");
    for name in
        ["m19-ambiguous-parameter-call", "m19-ambiguous-parameter-index", "m19-ambiguous-default-call"]
    {
        let source = std::fs::read_to_string(root.join(format!("{name}.lsc"))).unwrap();
        let directory = project(name, &source);
        let check = run(lsc, &directory, &["check", "--dev"]);
        let said = text(&check);
        assert!(
            !check.status.success() && said.contains("error: this line could continue the item above"),
            "{name}: {said}"
        );
        assert!(!said.contains("`lsc fix` makes the new-item edit"), "{name}: {said}");
        let fix = run(lsc, &directory, &["fix"]);
        assert!(!fix.status.success(), "{name}: {}", text(&fix));
        assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// A `[` line in a collection `for` arm, which may mean an index of the
/// item above, and a `-` line, which may mean a subtraction: the error
/// quotes the lines but names no `lsc fix` edit, and `lsc fix` leaves the
/// text and fails.
#[test]
fn lsc_fix_leaves_lines_that_read_both_ways() {
    let lsc = Path::new(lsc_test_compiler::path());
    for (name, main, quoted) in [
        (
            "for-arm",
            "fn main[log]():\n  xs = [10, 20, 30]\n  values = [\n    for i in [2, 3]:\n      xs\n      [0]\n  ]\n  print(values.length())\n",
            "help: inside the `[` on line 10, line 12, `xs`, ends an item, and line 13, `[0]`, starts with `[`",
        ),
        (
            "minus",
            "fn main[log]():\n  a = 10\n  values = [\n    a\n    - 3\n  ]\n  print(values.length())\n",
            "help: inside the `[` on line 10, line 11, `a`, ends an item, and line 12, `- 3`, starts with `-`",
        ),
    ] {
        let source = format!("{HEADER}{main}");
        let directory = project(name, &source);
        let check = run(lsc, &directory, &["check", "--dev"]);
        let said = text(&check);
        assert!(!check.status.success() && said.contains(quoted), "{name}: {said}");
        assert!(!said.contains("`lsc fix` makes the new-item edit"), "{name}: {said}");
        let fix = run(lsc, &directory, &["fix"]);
        assert!(!fix.status.success(), "{name}: {}", text(&fix));
        assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), source, "{name}");
    }
}
