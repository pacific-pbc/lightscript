//! Where a statement of a LightScript function is (`line_in`), or where
//! `fn main` starts (`line_of_main`), for the tests that expect a file's
//! line in a trace or a message: a docstring above the function moves it,
//! so a test reads the line from the file rather than hardcoding it.
#![allow(dead_code)]

// The test binary loads tests/support/code_mask.rs once, as `code_mask`,
// beside this module.
use crate::code_mask;

/// The 1-based line, in `text`, of the first line that starts with
/// `statement`, searched from the line that starts with `header` (that line
/// included) to the end of its function: the next non-blank line at column
/// 0. It reads `code_mask::mask_code(text)` (line numbers kept), so a
/// docstring, comment or literal that quotes the header or the statement
/// matches nothing, and neither ends the search; the header and the
/// statement must start with code. Panics when there is no `header` line,
/// or no such statement in that function, so a statement that moved out
/// of it is never found in a later one. A multi-line signature whose `):`
/// closes at column 0 also ends the search there, before the body, which
/// panics the same loud way.
pub fn line_in(text: &str, header: &str, statement: &str) -> usize {
    let text = code_mask::mask_code(text);
    let lines: Vec<&str> = text.lines().collect();
    let start =
        lines.iter().position(|line| line.starts_with(header)).unwrap_or_else(|| panic!("no `{header}`"));
    let end = lines[start + 1..]
        .iter()
        .position(|line| !line.trim().is_empty() && !line.starts_with([' ', '\t']))
        .map_or(lines.len(), |at| start + 1 + at);
    let at = lines[start..end]
        .iter()
        .position(|line| line.starts_with(statement))
        .unwrap_or_else(|| panic!("no `{statement}` in the function that starts with `{header}`"));
    start + at + 1
}

/// The 1-based line of `text` where `fn main` starts, read on
/// `code_mask::mask_code`'s lines (line numbers kept), so a docstring,
/// comment or multi-line literal quoting `fn main(` matches nothing.
pub fn line_of_main(text: &str) -> usize {
    1 + code_mask::mask_code(text)
        .lines()
        .position(|line| line.starts_with("fn main(") || line.starts_with("fn main["))
        .expect("no line of code starts with `fn main(` or `fn main[` at column 0")
}

#[test]
fn line_of_main_counts_comment_and_docstring_lines() {
    assert_eq!(line_of_main("// one\n// two\nfn main():\n  pass\n"), 3);
    assert_eq!(line_of_main("'''\none\ntwo\n'''\nfn main[log, task]():\n  pass\n"), 5);
    // A function whose name starts with `main` is not `main`.
    assert_eq!(line_of_main("fn mainLoop():\n  pass\n\nfn main():\n  pass\n"), 4);
    // A docstring that quotes `fn main(` at column 0 is not `main`.
    assert_eq!(line_of_main("'''\nfn main() runs it.\n'''\nfn main():\n  pass\n"), 4);
}

#[test]
#[should_panic(expected = "starts with `fn main(` or `fn main[` at column 0")]
fn line_of_main_names_the_spellings_it_accepts() {
    line_of_main("fn other():\n  pass\n");
}

#[test]
fn line_in_finds_the_statement_in_its_function() {
    let text = "'''\nDocs.\n'''\npub fn f(s: str) -> E:\n  x = 1\n  E(x)\n\nfn g():\n  pass\n";
    assert_eq!(line_in(text, "pub fn f(", "  E("), 6);
    assert_eq!(line_in(text, "pub fn f(", "pub fn f("), 4);
    // A docstring quoting the header or the statement at column 0 is
    // skipped, and its lines still count.
    let text = "'''\npub fn f(s: str) -> E:\n  E(x)\n'''\npub fn f(s: str) -> E:\n  x = 1\n  E(x)\n";
    assert_eq!(line_in(text, "pub fn f(", "  E("), 7);
    // A column-0 comment or multi-line literal inside the function neither
    // ends the search nor matches.
    let text = "fn f():\n# a note\n  s = \"\n  E(no)\n\"\n  E(x)\n";
    assert_eq!(line_in(text, "fn f(", "  E("), 6);
}

#[test]
#[should_panic(expected = "no `  E(` in the function that starts with `fn f(`")]
fn line_in_does_not_find_a_statement_of_a_later_function() {
    line_in("fn f():\n  pass\n\n'''Docs.'''\nfn g() -> E:\n  E(1)\n", "fn f(", "  E(");
}
