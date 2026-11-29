//! `lsc code <file>`: the file with every comment and docstring blanked by
//! the compiler's own lexer, every string literal and line break kept
//! (compiler/lsc2/code_tool.lsc; for the comment flag
//! day's text readers, as a consumer's scans that must tell a comment from
//! a string).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn source(name: &str, text: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lsc-code-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.lsc"));
    std::fs::write(&path, text).unwrap();
    path
}

fn code(name: &str, text: &str) -> Output {
    Command::new(lsc_test_compiler::path()).arg("code").arg(source(name, text)).output().unwrap()
}

/// The output of `lsc code` for `text`, which must succeed.
fn blanked(name: &str, text: &str) -> String {
    let out = code(name, text);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Each comment and docstring form becomes spaces; the code, and every line
/// break, stays where it was.
#[test]
fn comments_and_docstrings_become_spaces() {
    let text = "#!/usr/bin/env -S lsc run\n# a hash comment\n// a slash comment\n'''A docstring.'''\nfn f() -> int:\n  ###\n  inside a block\n  ###\n  1  # trailing\n\n/// A doc.\nfn main[log]():\n  _ <= log.out(f())\n";
    let out = blanked("forms", text);
    assert_eq!(out.lines().count(), text.lines().count(), "{out}");
    assert_eq!(out.len(), text.len(), "{out}");
    for gone in
        ["hash comment", "slash comment", "A docstring", "inside a block", "trailing", "A doc.", "#!", "###"]
    {
        assert!(!out.contains(gone), "{gone}: {out}");
    }
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[4], "fn f() -> int:");
    assert_eq!(lines[8].trim_end(), "  1");
    assert_eq!(lines[11], "fn main[log]():");
}

/// A multi-line `"..."` string whose lines start with `#` and `//` is a
/// string, so it stays whole, with the code after its close (a consumer's
/// clock-cache case).
#[test]
fn a_multiline_string_keeps_its_hash_and_slash_lines() {
    let text = "fn main[log]():\n  s = \"\n    # not a comment\n    // nor this\n    '''\n    ###\n    \"\n  _ <= log.out(s)  # a comment\n";
    let out = blanked("multiline", text);
    assert!(out.contains("    # not a comment\n"), "{out}");
    assert!(out.contains("    // nor this\n"), "{out}");
    assert!(out.contains("    '''\n"), "{out}");
    assert!(out.contains("    ###\n"), "{out}");
    assert!(out.contains("  _ <= log.out(s)"), "{out}");
    assert!(!out.contains("# a comment"), "{out}");
}

/// A `raw##'` string that holds a closed-looking `raw#'x'#` closes only at
/// `'##`: on one line, and as a multi-line raw string whose lines start
/// with `#` (a clock-cache case).
#[test]
fn a_raw_string_closes_by_its_hash_count() {
    let text = "fn main[log]():\n  a = raw##'raw#'x'# # still the string'##  # a comment\n  b = raw##'\n    raw#'x'# and more\n    # inside the raw string\n    '##\n  # after it, a comment\n  _ <= log.out(a + b)\n";
    let out = blanked("raw", text);
    assert!(out.contains("a = raw##'raw#'x'# # still the string'##"), "{out}");
    assert!(!out.contains("# a comment"), "{out}");
    assert!(out.contains("    raw#'x'# and more\n    # inside the raw string\n    '##"), "{out}");
    assert!(!out.contains("after it, a comment"), "{out}");
    assert!(out.contains("  _ <= log.out(a + b)"), "{out}");
}

/// Over every `.lsc` file of the compiler and of tests/programs, `lsc code`
/// places each token (its own check refuses a token whose text isn't the
/// source's bytes at its place) and keeps the length and every line break,
/// and each byte it keeps is the source's. A file the lexer refuses on its
/// own (tests/programs holds a few on purpose) is skipped, as the compiler
/// reads it.
#[test]
fn every_repo_source_places_every_token() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in ["compiler/lsc2", "tests/programs"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "lsc") {
                files.push(path);
            }
        }
    }
    files.sort();
    assert!(files.len() > 300, "{}", files.len());
    let mut read = 0;
    for file in &files {
        let out = Command::new(lsc_test_compiler::path()).arg("code").arg(file).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("please report it as a bug"), "{}: {stderr}", file.display());
        if !out.status.success() {
            continue;
        }
        read += 1;
        let text = std::fs::read(file).unwrap();
        assert_eq!(out.stdout.len(), text.len(), "{}", file.display());
        for (at, (o, s)) in out.stdout.iter().zip(text.iter()).enumerate() {
            assert!(*o == b' ' || o == s, "{} byte {at}: {} where the source has {}", file.display(), *o, *s);
            if *s == b'\n' {
                assert_eq!(*o, b'\n', "{} byte {at}", file.display());
            }
        }
    }
    assert!(read * 10 > files.len() * 9, "{read} of {}", files.len());
}

/// A file the lexer refuses is an error with its message, and no output.
#[test]
fn a_file_that_does_not_lex_is_an_error() {
    let out = code("unclosed", "fn main[log]():\n  ###\n  never closed\n");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("opens a block comment that no `###` line closes"));
}
