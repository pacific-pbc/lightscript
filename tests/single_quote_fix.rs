//! `lsc fix`'s `single-quote-strings` rule (compiler/lsc2/fix_syntax.lsc,
//! `fxPlainQuotes`): each plain
//! `'...'` on one line is written `"..."`, and the program then runs, a
//! one-character `'a'` too (and `char'a'` where it is compared with an
//! integer: `char-literals`); one that holds `${` interpolates, and
//! `lsc fix` notes its line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("single-quote")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc writes to standard output.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

const BEFORE: &str = "fn main[log]():
  a = 'one'
  b = \"two, 'kept'\"
  c = 'it\\'s \"quoted\"'
  _ <= log.out(a + b + c)
";

const AFTER: &str = "fn main[log]():
  a = \"one\"
  b = \"two, 'kept'\"
  c = \"it's \\\"quoted\\\"\"
  _ <= log.out(a + b + c)
";

/// Two plain `'...'` strings, one with an escaped `'` and a `"` inside: the
/// error shows both lines as they should read; `lsc fix` writes each as `"..."` and reports the
/// rule; a `'` inside a `"..."` stays; the program runs.
#[test]
fn lsc_fix_writes_plain_single_quoted_strings_as_double_quoted() {
    let dir = workspace("strings", BEFORE);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("a plain `'...'` is reserved"), "{said}");
    // The help shows each line as `lsc fix` writes it (`plainQuoteHelp`).
    assert!(said.contains("  help: line 2: `a = \"one\"`"), "{said}");
    assert!(said.contains("  help: line 4: `c = \"it's \\\"quoted\\\"\"`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("single-quote-strings"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), AFTER);
    assert_eq!(ran(&dir), "onetwo, 'kept'it's \"quoted\"\n");
}

/// A one-character `'a'` may mean a code point or a string: the rule
/// writes it `"a"` as it does the longer `'abc'`, and where it is compared
/// with an integer, a byte here, `char-literals` writes `char'b'`; the
/// program runs.
#[test]
fn lsc_fix_writes_a_one_character_single_quote_by_its_type() {
    let source = "fn main[log]():\n  d = 'abc'\n  c = 'a'\n  let n = 0\n  for b in \"ab\".bytes():\n    if b == 'b': now n = n.add(1, saturate)\n  _ <= log.out(c + d + n.text())\n";
    let dir = workspace("char", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  d = \"abc\"\n  c = \"a\"\n  let n = 0\n  for b in \"ab\".bytes():\n    if b == char'b': now n = n.add(1, saturate)\n  _ <= log.out(c + d + n.text())\n"
    );
    assert_eq!(ran(&dir), "aabc1\n");
}

/// A JavaScript habit, `'Hello ${name}'`: `${` means interpolation, so the
/// rewrite gives `f'Hello ${name}'`, and
/// `lsc fix` prints a note with the line as it now reads and where `\${`
/// keeps the text instead. A plain quote without `${` gets no note.
#[test]
fn lsc_fix_notes_a_single_quote_that_now_interpolates() {
    let source = "fn main[log]():\n  name = 'Ana'\n  _ <= log.out('Hello ${name}')\n";
    let dir = workspace("interpolates", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  name = \"Ana\"\n  _ <= log.out(f'Hello ${name}')\n"
    );
    assert!(
        said.contains("main.lsc:3: note: a plain `'...'` that holds `${` interpolates now; line 3 reads `_ <= log.out(f'Hello ${name}')`: write `\\${` where the text was meant as written"),
        "{said}"
    );
    assert!(!said.contains("main.lsc:2: note"), "{said}");
    assert_eq!(ran(&dir), "Hello Ana\n");
}

/// An old spelling the lexer meets first, an interpolating `"${x}"` on
/// line 3, does not stop the rule: `lsc fix` writes the plain `'abc'` on
/// line 4 as `"abc"` and the old string as `f'...'`, and the program runs.
#[test]
fn lsc_fix_writes_single_quotes_after_another_error_comes_first() {
    let source = "fn main[log]():\n  n = 2\n  a = \"n is ${n}\"\n  b = 'abc'\n  _ <= log.out(a + b)\n";
    let dir = workspace("after-old", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  n = 2\n  a = f'n is ${n}'\n  b = \"abc\"\n  _ <= log.out(a + b)\n"
    );
    assert_eq!(ran(&dir), "n is 2abc\n");
}
