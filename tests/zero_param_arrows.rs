//! A closure with no parameters is `=> e`.
//! An inline `() => e`, and a block call's `(): () =>`, `(): =>` and
//! `() { => x }`, compile with a note: a `warning:` line with no lint, so
//! no `// allow:` line turns it off. `lsc fix` rewrites each one so that
//! every statement parses as it did, the program prints what it printed,
//! and no note is left; `lsc fmt` keeps the old tokens as written. lsc2
//! prints the same notes (tests/compiler_lsc2_fix.rs holds its rewrites to
//! lsc's).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PARENS: &str = "`() =>` is written `=> …`: `lsc fix` rewrites it";
const BLOCK_PARENS: &str =
    "a block with no parameters opens with `:` alone: `lsc fix` rewrites `(): () =>` to `():`";
const BLOCK_ARROW: &str = "a block with no parameters opens with `:` alone: `lsc fix` removes the `=>`";

/// The functions each case's `main` calls, on lines 1 to 7.
const HEADER: &str =
    "fn value<R>(body: () -> R) -> R:\n  body()\n\nfn twice(body: () -> unit):\n  body()\n  body()\n\n";

/// One program: `main`'s body (from line 9), the notes `check` prints
/// (`line:column: message`), `main`'s body after `lsc fix`, and what both
/// print.
struct Case {
    name: &'static str,
    body: &'static str,
    notes: &'static [(u32, u32, &'static str)],
    fixed: &'static str,
    prints: &'static [&'static str],
}

const CASES: &[Case] = &[
    Case {
        name: "inline",
        body: "  old = () => 16\n  _ <= log.out(old())\n",
        notes: &[(9, 9, PARENS)],
        fixed: "  old = => 16\n  _ <= log.out(old())\n",
        prints: &["16"],
    },
    Case {
        name: "block-parens",
        body: "  twice(): () => _ <= log.out(\"parens\")\n",
        notes: &[(9, 12, BLOCK_PARENS)],
        fixed: "  twice(): _ <= log.out(\"parens\")\n",
        prints: &["parens", "parens"],
    },
    Case {
        name: "block-arrow",
        body: "  twice(): => _ <= log.out(\"arrow\")\n",
        notes: &[(9, 12, BLOCK_ARROW)],
        fixed: "  twice(): _ <= log.out(\"arrow\")\n",
        prints: &["arrow", "arrow"],
    },
    Case {
        name: "brace-arrow",
        body: "  twice() { => _ <= log.out(\"brace\") }\n",
        notes: &[(9, 13, BLOCK_ARROW)],
        fixed: "  twice() { _ <= log.out(\"brace\") }\n",
        prints: &["brace", "brace"],
    },
    Case {
        name: "brace-parens",
        body: "  four = value() { () => 4 }\n  _ <= log.out(four)\n",
        notes: &[(9, 20, BLOCK_PARENS)],
        fixed: "  four = value() { 4 }\n  _ <= log.out(four)\n",
        prints: &["4"],
    },
    Case {
        name: "block-parens-lines",
        body: "  twice(): () =>\n    _ <= log.out(\"lines\")\n",
        notes: &[(9, 12, BLOCK_PARENS)],
        fixed: "  twice():\n    _ <= log.out(\"lines\")\n",
        prints: &["lines", "lines"],
    },
    // The block's one statement is itself a closure: without the `( )`,
    // its `x =>` would read as the block's parameter.
    Case {
        name: "block-closure-statement",
        body: "  w = value(): () => x => x + 1\n  _ <= log.out(w(16))\n",
        notes: &[(9, 16, BLOCK_PARENS)],
        fixed: "  w = value(): (x => x + 1)\n  _ <= log.out(w(16))\n",
        prints: &["17"],
    },
    // A collision: `=> copy` at the start of the line would read the
    // name on the line above as its parameter, so the rewrite keeps the
    // closure its own statement with `( )`.
    Case {
        name: "joins-the-line-above",
        body: "  k = value():\n    ten = 10\n    copy = ten\n    () => copy\n  _ <= log.out(k())\n",
        notes: &[(12, 5, PARENS)],
        fixed: "  k = value():\n    ten = 10\n    copy = ten\n    (=> copy)\n  _ <= log.out(k())\n",
        prints: &["10"],
    },
    // A block's `() =>` and the closure it holds, each with its note.
    Case {
        name: "block-and-inline",
        body: "  g = value(): () => () => 10\n  _ <= log.out(g())\n",
        notes: &[(9, 16, BLOCK_PARENS), (9, 22, PARENS)],
        fixed: "  g = value(): (=> 10)\n  _ <= log.out(g())\n",
        prints: &["10"],
    },
    // An `// allow:` line (at column 1) names a lint, and a note has none.
    Case {
        name: "allow",
        body: "// allow: naming\n  old = () => 3\n  _ <= log.out(old())\n",
        notes: &[(10, 9, PARENS)],
        fixed: "// allow: naming\n  old = => 3\n  _ <= log.out(old())\n",
        prints: &["3"],
    },
];

fn program(body: &str) -> String {
    format!("{HEADER}fn main[log]():\n{body}")
}

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("zero-param-arrows")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn run(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    Command::new(compiler).args(args).arg("main.lsc").current_dir(directory).output().unwrap()
}

/// The `warning:` lines of `output`, each `line:column: message`.
fn notes(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("main.lsc:"))
        .filter_map(|rest| {
            let (place, message) = rest.split_once(": warning: ")?;
            Some(format!("{place}: {message}"))
        })
        .collect()
}

fn expected(case: &Case) -> Vec<String> {
    case.notes.iter().map(|(line, column, message)| format!("{line}:{column}: {message}")).collect()
}

fn stdout(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout).lines().map(str::to_string).collect()
}

/// Each case checks with exactly its notes, `lsc fix` writes its fixed
/// text, which checks with none, and both run and print the same lines.
#[test]
fn each_note_prints_and_lsc_fix_clears_it() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, &program(case.body));
        let check = run(lsc, &directory, &["check", "--dev"]);
        if !check.status.success() || notes(&check) != expected(case) {
            failures.push(format!(
                "{}: expected notes {:#?}, got status {:?}, stderr:\n{}",
                case.name,
                expected(case),
                check.status.code(),
                String::from_utf8_lossy(&check.stderr)
            ));
            continue;
        }
        let before = run(lsc, &directory, &["run", "--dev"]);
        let fix = run(lsc, &directory, &["fix"]);
        let text = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if !fix.status.success() || text != program(case.fixed) {
            failures.push(format!(
                "{}: `lsc fix` exited {:?} and wrote\n{text}\nnot\n{}\nstderr:\n{}",
                case.name,
                fix.status.code(),
                program(case.fixed),
                String::from_utf8_lossy(&fix.stderr)
            ));
            continue;
        }
        let summary =
            String::from_utf8_lossy(&fix.stdout).to_string() + &String::from_utf8_lossy(&fix.stderr);
        if !summary.contains("zero-param-arrows") {
            failures.push(format!("{}: `lsc fix` names no zero-param-arrows rule:\n{summary}", case.name));
        }
        let after = run(lsc, &directory, &["check", "--dev"]);
        if !after.status.success() || !notes(&after).is_empty() {
            failures.push(format!(
                "{}: the fixed program checks with\n{}",
                case.name,
                String::from_utf8_lossy(&after.stderr)
            ));
        }
        let fixed = run(lsc, &directory, &["run", "--dev"]);
        if !before.status.success() || stdout(&before) != case.prints || stdout(&fixed) != case.prints {
            failures.push(format!(
                "{}: expected {:?} before and after `lsc fix`, got {:?} (status {:?}) and {:?} (status {:?})",
                case.name,
                case.prints,
                stdout(&before),
                before.status.code(),
                stdout(&fixed),
                fixed.status.code()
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

/// `lsc fmt` keeps `() =>` and a block's `=>` as written, so the note
/// stays until `lsc fix` runs.
#[test]
fn lsc_fmt_keeps_the_old_tokens() {
    let lsc = Path::new(lsc_test_compiler::path());
    for case in CASES.iter().filter(|case| ["inline", "block-parens", "block-arrow"].contains(&case.name)) {
        let directory = project(&format!("fmt-{}", case.name), &program(case.body));
        let fmt = run(lsc, &directory, &["fmt"]);
        assert!(fmt.status.success(), "{}: {}", case.name, String::from_utf8_lossy(&fmt.stderr));
        let text = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        let shown = String::from_utf8_lossy(&fmt.stdout);
        assert!(
            [text.as_str(), shown.as_ref()].iter().all(|t| t.is_empty() || *t == program(case.body)),
            "{}: `lsc fmt` changed\n{}\nto\n{text}\n{shown}",
            case.name,
            program(case.body)
        );
    }
}

/// A closure head still reads across lines (a collision): after
/// `copy = n`, a line that starts with `=>` makes `n` the closure's
/// parameter, as it did before, with no note and nothing to fix.
#[test]
fn a_closure_head_still_reads_across_lines() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn main[log]():\n  copy = n\n  => n + 1\n  _ <= log.out(copy(5))\n";
    let directory = project("across-lines", source);
    let ran = run(lsc, &directory, &["run", "--dev"]);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(stdout(&ran), ["6"]);
    assert!(notes(&ran).is_empty(), "{}", String::from_utf8_lossy(&ran.stderr));
    let fix = run(lsc, &directory, &["fix", "--check"]);
    assert!(fix.status.success(), "{}", String::from_utf8_lossy(&fix.stderr));
}

/// A program with a comment inside two of its three `() =>`, with no
/// `HEADER`. Before the fix, lsc2 could not build a block function
/// that nothing calls ("lsc2 found no label for a closure's frame"), and
/// an lsc2 released before it still cannot.
const COMMENTS: &str = "fn main[log]():\n  later = ( // keep: deferred\n  ) => 42\n  soon = () // why\n    => 7\n  plain = () => 1\n  _ <= log.out(later() + soon() + plain())\n";

/// `lsc fix` takes out no comment: an arrow
/// whose rewrite would delete one stays as written, with its note, and
/// the others are fixed. lsc2's fix writes the same text.
#[test]
fn lsc_fix_keeps_a_comment_inside_the_arrow() {
    let lsc = Path::new(lsc_test_compiler::path());
    let fixed = COMMENTS.replace("plain = () => 1", "plain = => 1");
    let mut failures = Vec::new();
    for (name, compiler) in [("lsc", lsc), ("lsc2", shared_lsc2::lsc2())] {
        let directory = project(&format!("comments-{name}"), COMMENTS);
        let check = run(compiler, &directory, &["check", "--dev"]);
        let want = [(2, 11), (4, 10), (6, 11)].map(|(line, column)| format!("{line}:{column}: {PARENS}"));
        if !check.status.success() || notes(&check) != want {
            failures.push(format!("{name}: check printed\n{}", String::from_utf8_lossy(&check.stderr)));
            continue;
        }
        let fix = run(compiler, &directory, &["fix"]);
        let text = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if !fix.status.success() || text != fixed {
            failures.push(format!(
                "{name}: `fix` exited {:?} and wrote\n{text}\nnot\n{fixed}\nstderr:\n{}",
                fix.status.code(),
                String::from_utf8_lossy(&fix.stderr)
            ));
            continue;
        }
        let ran = run(compiler, &directory, &["run", "--dev"]);
        if stdout(&ran) != ["50"] {
            failures
                .push(format!("{name}: the fixed program printed\n{}", String::from_utf8_lossy(&ran.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// lsc2 prints lsc's notes, in the same places and words.
#[test]
fn lsc2_prints_the_same_notes() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(&format!("lsc2-{}", case.name), &program(case.body));
        let want = run(lsc, &directory, &["check", "--dev"]);
        let got = run(shared_lsc2::lsc2(), &directory, &["check", "--dev"]);
        if notes(&got) != notes(&want) || got.status.success() != want.status.success() {
            failures.push(format!(
                "{}: lsc printed\n{}\nlsc2 printed\n{}",
                case.name,
                String::from_utf8_lossy(&want.stderr),
                String::from_utf8_lossy(&got.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
