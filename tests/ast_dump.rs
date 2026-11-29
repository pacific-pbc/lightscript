//! `lsc ast <file>`, the syntax tree as text (compiler/lsc2/dump.lsc), in
//! the format the Rust lsc's src/ast_dump.rs printed:
//!
//! 1. each tests/ast/<name>.lsc dumps to <name>.ast;
//! 2. every program in tests/programs dumps;
//! 3. a parse error prints as `lsc check` prints it, and fails;
//! 4. `lsc ast` takes exactly one file.
//!
//! The check that the .ast files together reach every kind of line, which
//! read the kinds from src/ast_dump.rs's text, went with the Rust lsc's
//! sources.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lsc(args: &[&Path]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(root()).args(args).output().unwrap()
}

fn ast(source: &Path) -> Output {
    lsc(&[Path::new("ast"), source])
}

/// The files in `dir` whose names end with `suffix`, sorted.
fn files(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().ends_with(suffix))
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no {suffix} files in {}", dir.display());
    found
}

fn stdout(output: &Output, source: &Path) -> String {
    assert!(
        output.status.success(),
        "lsc ast {}: {:?}\n{}",
        source.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// Where two dumps part: the first line that differs, with its number.
fn first_difference(expected: &str, got: &str) -> String {
    let (mut want, mut have) = (expected.lines(), got.lines());
    let mut number = 1;
    loop {
        match (want.next(), have.next()) {
            (Some(a), Some(b)) if a == b => number += 1,
            (a, b) => {
                let shown = |line: Option<&str>| line.unwrap_or("(the end)").to_string();
                return format!("line {number}:\n--- expected\n{}\n--- got\n{}", shown(a), shown(b));
            }
        }
    }
}

/// A change to the tree or to the dump changes a .ast file: regenerate it
/// with `lsc ast tests/ast/<name>.lsc > tests/ast/<name>.ast` and read the
/// diff.
#[test]
fn golden_files_dump_as_expected() {
    let mut failures = Vec::new();
    for source in files(&root().join("tests/ast"), ".lsc") {
        let expected = std::fs::read_to_string(source.with_extension("ast")).unwrap();
        let got = stdout(&ast(&source), &source);
        if got != expected {
            failures.push(format!("{}: {}", source.display(), first_difference(&expected, &got)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_program_dumps() {
    for source in files(&root().join("tests/programs"), ".lsc") {
        let dump = stdout(&ast(&source), &source);
        assert!(
            dump.lines().any(|line| line.starts_with("fn ")),
            "{}: no function:\n{dump}",
            source.display()
        );
    }
}

/// The error programs the parser refuses: `lsc ast` prints the line `lsc
/// check` prints, prints nothing on stdout, and fails.
#[test]
fn a_parse_error_prints_as_lsc_check_prints_it() {
    let mut refused = 0;
    for source in files(&root().join("tests/errors"), ".lsc") {
        let output = ast(&source);
        if output.status.success() {
            continue;
        }
        refused += 1;
        let check = lsc(&[Path::new("check"), &source]);
        assert!(!check.status.success(), "lsc check accepted {}", source.display());
        // `lsc check` ends a failure with the `lsc doc` line (src/doc.rs),
        // and starts one whose error `lsc fix` repairs with the line that
        // says so (compiler/lsc2/tool_output.lsc, `fixFirstLine`); after a
        // plain `'...'`, it adds the error the quote hides
        // (compiler/lsc2/quote_next.lsc). `lsc ast` serves lsc2's compare
        // test, and prints none of them.
        let check_text = String::from_utf8_lossy(&check.stderr).into_owned();
        let before_next = check_text
            .find("with every plain `'...'` written as")
            .map_or(check_text.as_str(), |at| &check_text[..at]);
        let check_stderr: String = before_next
            .split_inclusive('\n')
            .filter(|l| !l.starts_with("the language reference") && !l.starts_with("`lsc fix "))
            .collect();
        assert_eq!(String::from_utf8_lossy(&output.stderr), check_stderr, "{}", source.display());
        assert!(output.stdout.is_empty(), "{}: lsc ast printed a tree and failed", source.display());
    }
    assert!(refused > 0, "the parser refused no program in tests/errors");
}

#[test]
fn lsc_ast_takes_exactly_one_file() {
    let program = root().join("tests/ast/items.lsc");
    for args in [vec![], vec![program.as_path(), program.as_path()], vec![Path::new("tests/ast")]] {
        let mut full = vec![Path::new("ast")];
        full.extend(args.iter().copied());
        let output = lsc(&full);
        assert!(!output.status.success(), "lsc ast {args:?} succeeded");
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"), "lsc ast {args:?}");
    }
}

/// `dom.read.Event` is the one type name with two dots (the callable's
/// `event` parameter): it parses; every other
/// two-dot name (`a.b.C`, `dom.write.C`, `dom.read.Foo`) is refused at its
/// second dot as before, and a third dot after `dom.read.Event` is refused
/// at that dot, so the special case cannot widen (tests/errors/type-*-dots-*.lsc).
#[test]
fn only_dom_read_event_has_two_dots() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ast_dump_dots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = |name: &str, ty: &str| {
        let path = dir.join(name);
        std::fs::write(&path, format!("fn f(x: {ty}) -> int:\n  0\n\nfn main():\n  pass\n")).unwrap();
        path
    };
    let ok = source("ok.lsc", "dom.read.Event");
    let dump = stdout(&ast(&ok), &ok);
    assert!(dump.contains("dom.read.Event"), "the type name is not in the dump:\n{dump}");
    // The column of the dot the parser stops at: the second, as before (the third for `dom.read.Event.More`).
    for (name, ty, col) in [
        ("module.lsc", "a.b.C", 12),
        ("other.lsc", "dom.write.C", 18),
        ("fourth.lsc", "dom.read.Event.More", 23),
        ("read.lsc", "dom.read.x.C", 17),
        ("two.lsc", "dom.read.Foo", 17),
    ] {
        let path = source(name, ty);
        let out = ast(&path);
        assert!(!out.status.success(), "{ty} parsed");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let want = format!("{}:1:{col}: error: expected `,` or a new line, found `.`", path.display());
        assert!(stderr.contains(&want), "{ty}: expected {want:?} in:\n{stderr}");
    }
}
