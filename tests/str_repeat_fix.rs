//! `lsc fix`'s `str-repeat` rule (compiler/lsc2/fix_repeat.lsc): `s * n`
//! or `n * s` of a `str` and an `int` is `s.repeat(n)`, where both
//! operands are names, literals, fields or calls on one line, as the
//! error's help says (`strRepeatHelp`). Any other form keeps its error and
//! its function is set aside, with the rest of the file fixed; a sized
//! count's help names no `lsc fix`, so the fix never stands aside for it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("str-repeat-fix")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn lsc(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .arg("main.lsc")
        .current_dir(directory)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

/// Each form the rule writes: the line before, the line after, and what
/// the fixed program prints.
const WRITTEN: &[(&str, &str, &str, &str)] = &[
    ("name", "  print(\"-\" * width)", "  print(\"-\".repeat(width))", "-----"),
    ("int-literal", "  print((\"x\" * 3).length())", "  print((\"x\".repeat(3)).length())", "3"),
    ("field", "  print(\"=\" * box.width)", "  print(\"=\".repeat(box.width))", "====="),
    ("call", "  print(\"+\" * twice(1))", "  print(\"+\".repeat(twice(1)))", "++"),
    ("int-first", "  print(2 * \"ab\")", "  print(\"ab\".repeat(2))", "abab"),
];

const HEAD: &str = "struct Box:\n  width: int\n\nfn twice(n: int) -> int: n.add(n, saturate)\n\nfn main():\n  width = 5\n  box = Box(width: 5)\n";

#[test]
fn lsc_fix_writes_each_simple_repeat() {
    let mut failures = Vec::new();
    for (name, before, after, prints) in WRITTEN {
        let source = format!("{HEAD}{before}\n");
        let directory = project(name, &source);
        let checked = text(&lsc(&directory, &["check", "--dev"]));
        if !checked.contains("`lsc fix <file>` makes this edit where both operands are names, literals, fields or calls on one line") {
            failures.push(format!("{name}: no fix help:\n{checked}"));
            continue;
        }
        let fixed = lsc(&directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if !fixed.status.success()
            || written != format!("{HEAD}{after}\n")
            || !text(&fixed).contains("str-repeat")
        {
            failures.push(format!(
                "{name}: `lsc fix` exited {:?} and wrote\n{written}\n{}",
                fixed.status.code(),
                text(&fixed)
            ));
            continue;
        }
        let ran = lsc(&directory, &["run", "--dev"]);
        if String::from_utf8_lossy(&ran.stdout).trim_end() != *prints {
            failures.push(format!(
                "{name}: printed {:?}, not {prints:?}\n{}",
                String::from_utf8_lossy(&ran.stdout),
                text(&ran)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A count in parentheses keeps its error, and its function is set aside
/// while another function's repeat is still written.
#[test]
fn lsc_fix_sets_aside_a_repeat_it_cannot_write() {
    let source = "fn rule(width: int) -> str:\n  \"=\" * (width + 2)\n\nfn main():\n  width = 3\n  print(\"-\" * width)\n  print(rule(1))\n";
    let directory = project("paren", source);
    let fixed = lsc(&directory, &["fix"]);
    let said = text(&fixed);
    let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    assert!(!fixed.status.success(), "{said}");
    assert!(!said.contains("stands aside"), "{said}");
    assert!(said.contains("main.lsc:2:3: error: expected `int`, found `str`"), "{said}");
    assert_eq!(written, source.replace("\"-\" * width", "\"-\".repeat(width)"), "{said}");
}

/// A sized count's help names no `lsc fix`, in either order, and `lsc
/// fix` leaves that line and sets its function aside rather than
/// standing aside for the whole file, while another function's repeat
/// is still written.
#[test]
fn a_sized_count_gets_help_without_lsc_fix() {
    let mut failures = Vec::new();
    for (name, line) in [("count-first", "  n * \"-\"\n"), ("count-last", "  \"-\" * n\n")] {
        let source = format!(
            "fn line(n: uint32) -> str:\n{line}\nfn main():\n  width = 3\n  print(\"-\" * width)\n  print(line(2))\n"
        );
        let directory = project(&format!("sized-{name}"), &source);
        let checked = text(&lsc(&directory, &["check", "--dev"]));
        if !checked
            .contains("help: a `str` repeats with `.repeat(n)` of an `int` `n`, as in `\"-\".repeat(n)`\n")
        {
            failures.push(format!("{name}: no plain help:\n{checked}"));
        }
        if checked.contains("lsc fix <file>` makes this edit where")
            && checked.matches("makes this edit where").count() > 1
        {
            failures.push(format!("{name}: the sized count's help names `lsc fix`:\n{checked}"));
        }
        let fixed = lsc(&directory, &["fix"]);
        let said = text(&fixed);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if said.contains("stands aside") || written != source.replace("\"-\" * width", "\"-\".repeat(width)")
        {
            failures.push(format!("{name}: `lsc fix` wrote\n{written}\n{said}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
