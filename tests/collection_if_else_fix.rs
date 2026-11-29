//! A line-leading `elif` or `else` where the lines of a collection `if` and of an
//! `if` expression in its arm both start joined the `if` expression before, and is now the error
//! "ambiguous `else`: put the inner `if` on its own line". `lsc fix` puts
//! the `if` expression and its whole `elif` and `else` chain in
//! parentheses, which keeps that join, so the program prints what the old
//! one did; the fixed text checks clean and a second `lsc fix --check`
//! changes nothing. lsc2 makes the same rewrite (tests/compiler_lsc2_fix.rs,
//! `collection-if-else`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `main`'s first lines, before each case's body.
const HEADER: &str = "fn main[log]():\n  flag = true\n  off = false\n  none: int | null = null\n";

/// One program: `main`'s body after `HEADER`, the body `lsc fix` writes,
/// and what the old join printed.
struct Case {
    name: &'static str,
    body: &'static str,
    fixed: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    // Both `if`s on one line, with a lone `else`.
    Case {
        name: "one-line-else",
        body: "  values = [\n    if flag: none ?: if off: 2\n    else: 3\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: none ?: (if off: 2\n    else: 3)\n  ]\n  print(values)\n",
        prints: "[3]",
    },
    // An `elif` chain: the parentheses take the whole chain.
    Case {
        name: "one-line-elif",
        body: "  values = [\n    if flag: none ?: if off: 2\n    elif off: 4\n    else: 3\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: none ?: (if off: 2\n    elif off: 4\n    else: 3)\n  ]\n  print(values)\n",
        prints: "[3]",
    },
    // The `if` expression on a line of its own at the collection `if`'s
    // indent.
    Case {
        name: "separate-lines",
        body: "  values = [\n    if flag: none ?:\n    if off: 2\n    else: 3\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: none ?:\n    (if off: 2\n    else: 3)\n  ]\n  print(values)\n",
        prints: "[3]",
    },
    // The collection `if`'s arm on the next line, at its indent.
    Case {
        name: "arm-line",
        body: "  values = [\n    if flag:\n    none ?: if off: 2\n    else: 3\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag:\n    none ?: (if off: 2\n    else: 3)\n  ]\n  print(values)\n",
        prints: "[3]",
    },
    // The brace form.
    Case {
        name: "brace",
        body: "  values = [\n    if flag: if off { 1 }\n    else { 2 }\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: (if off { 1 }\n    else { 2 })\n  ]\n  print(values)\n",
        prints: "[2]",
    },
    // An `if` expression chain inside another's, each with its old join:
    // the parentheses take the outer chain only, since an `(` before the
    // inner `if` would move it off its `else`'s column.
    Case {
        name: "nested",
        body: "  values = [\n    if flag: none ?: if off: none ?:\n    if off: 2\n    else: 3\n    else: 4\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: none ?: (if off: none ?:\n    if off: 2\n    else: 3\n    else: 4)\n  ]\n  print(values)\n",
        prints: "[4]",
    },
    // Two in one list.
    Case {
        name: "two",
        body: "  values = [\n    if flag: none ?: if off: 2\n    else: 3\n    if flag: none ?: if flag: 4\n    else: 5\n  ]\n  print(values)\n",
        fixed: "  values = [\n    if flag: none ?: (if off: 2\n    else: 3)\n    if flag: none ?: (if flag: 4\n    else: 5)\n  ]\n  print(values)\n",
        prints: "[3, 4]",
    },
];

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("collection-if-else-fix")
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

/// Each case is the ambiguous `else` error with its help line; `lsc fix`
/// writes its fixed text, under the `collection-if-else` rule; the result
/// checks clean, prints what the old join printed, and needs no more fixing.
#[test]
fn lsc_fix_keeps_the_old_join_in_parentheses() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, &format!("{HEADER}{}", case.body));
        let check = run(lsc, &directory, &["check", "--dev"]);
        let said = text(&check);
        if check.status.success()
            || !said.contains("error: ambiguous `else`: put the inner `if` on its own line")
            || !said.contains("help: this `else` joined the inner `if` before; `lsc fix` puts that `if`")
        {
            failures.push(format!("{}: `lsc check` exited {:?}:\n{said}", case.name, check.status.code()));
            continue;
        }
        let fix = run(lsc, &directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        let want = format!("{HEADER}{}", case.fixed);
        if !fix.status.success() || written != want {
            failures.push(format!(
                "{}: `lsc fix` exited {:?} and wrote\n{written}\nnot\n{want}\n{}",
                case.name,
                fix.status.code(),
                text(&fix)
            ));
            continue;
        }
        if !text(&fix).contains("collection-if-else") {
            failures.push(format!(
                "{}: `lsc fix` names no collection-if-else rule:\n{}",
                case.name,
                text(&fix)
            ));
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

/// Two collection `if`s whose lines start at the `else`'s column are the
/// error with no help line, and `lsc fix` leaves them: no old parse took
/// that `else` either.
#[test]
fn lsc_fix_leaves_two_collection_ifs() {
    let lsc = Path::new(lsc_test_compiler::path());
    let body = "  values = [\n    if flag: if off: 2\n    else: 3\n  ]\n  print(values)\n";
    let source = format!("{HEADER}{body}");
    let directory = project("two-collection-ifs", &source);
    let check = run(lsc, &directory, &["check", "--dev"]);
    let said = text(&check);
    assert!(!check.status.success() && said.contains("ambiguous `else`"), "{said}");
    assert!(!said.contains("help: this `else` joined"), "{said}");
    let fix = run(lsc, &directory, &["fix"]);
    assert!(!fix.status.success(), "{}", text(&fix));
    assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), source);
}
