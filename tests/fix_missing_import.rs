//! `lsc fix`'s `missing-import` rule (compiler/lsc2/fix_missing_import.lsc):
//! a package lsc carries, used as `X.y` with no import of it, is the error
//! "`X` in `X.y` is not an imported module: add `import lsc/X`", whose help
//! promises the edit; `lsc fix` writes `import lsc/X` among the file's
//! imports, where its path sorts, or above its first line of code
//! (a tuning replay of release a9329f00: 57 fix-arm rows, 48 of them
//! `testing.`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("missing-import")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What `lsc check main.lsc` in `dir` says.
fn checked(dir: &Path) -> String {
    let check = lsc(dir, &["check", "main.lsc"]);
    text(&check.stderr) + &text(&check.stdout)
}

/// What the program in `dir`'s main.lsc prints under `lsc run --dev`.
fn ran(dir: &Path) -> String {
    let run = lsc(dir, &["run", "--dev", "main.lsc"]);
    assert!(run.status.success(), "run: {}", text(&run.stderr));
    text(&run.stdout)
}

fn source_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("main.lsc")).unwrap()
}

const PROMISE: &str = "`lsc fix` makes this edit: it writes `import lsc/testing` among the file's imports";

/// Each place the import goes: the check promises it, `lsc fix` writes
/// exactly it under its rule, and the program runs.
#[test]
fn lsc_fix_writes_the_import() {
    let cases = [
        (
            "no-imports-yet",
            "// One check.\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n",
            "// One check.\nimport lsc/testing\n\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n",
            "true\n",
        ),
        (
            "beside-a-selective-import",
            "import lsc/testing.{expectEqual}\n\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n  print(expectEqual(1, 1) is null)\n",
            "import lsc/testing.{expectEqual}\nimport lsc/testing\n\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n  print(expectEqual(1, 1) is null)\n",
            "true\ntrue\n",
        ),
        (
            "sorted-among-imports",
            "import lsc/sha256\n\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
            "import lsc/sha256\nimport lsc/testing\n\nfn check(n: int) -> null | testing.TestFailure:\n  if n != 1: return testing.TestFailure(message: \"not one\", at: \"\")\n  null\n\nfn main():\n  print(check(1) is null)\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
            "true\n64\n",
        ),
    ];
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let said = checked(&dir);
        assert!(
            said.contains("`testing` in `testing.TestFailure` is not an imported module"),
            "{name}: {said}"
        );
        assert!(said.contains(PROMISE), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("missing-import"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), after, "{name}");
        assert_eq!(ran(&dir), printed, "{name}");
    }
}

/// A name lsc carries no package of keeps its error, with no promise and no
/// edit: the rule never names a module that does not exist.
#[test]
fn lsc_fix_leaves_a_name_lsc_carries_no_package_of() {
    let source = "fn check(n: int) -> null | job.Failed:\n  null\n\nfn main():\n  print(check(1) is null)\n";
    let dir = workspace("not-carried", source);
    let said = checked(&dir);
    assert!(said.contains("`job` in `job.Failed` is not an imported module: add `import job`"), "{said}");
    assert!(!said.contains("`lsc fix`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("missing-import"), "{}", text(&fix.stderr));
    assert_eq!(source_of(&dir), source);
}

/// `no-module-imports`: an `import lsc/X` of a package lsc does not carry,
/// which nothing in the file reads, goes; the program then loads and runs.
#[test]
fn lsc_fix_drops_an_import_of_no_module_that_nothing_reads() {
    let before = "import lsc/strings\nimport lsc/io\n\nfn main():\n  print(\"a,b\".split(\",\").length())\n";
    let dir = workspace("no-module", before);
    let said = checked(&dir);
    assert!(said.contains("`import lsc/strings` names no module"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("no-module-imports at 2 places"), "{}", text(&fix.stderr));
    assert_eq!(source_of(&dir), "fn main():\n  print(\"a,b\".split(\",\").length())\n");
    assert_eq!(ran(&dir), "2\n");
}

/// What `no-module-imports` leaves: an import the file reads, one that
/// selects names, and a longer path; no other module is named in its place.
#[test]
fn lsc_fix_leaves_an_import_of_no_module_the_file_reads() {
    for (name, source) in [
        ("read", "import lsc/crypto\n\nfn main():\n  print(crypto.sha256(\"a\"))\n"),
        ("selects", "import lsc/crypto.{sha256}\n\nfn main():\n  print(sha256(\"a\"))\n"),
        ("longer-path", "import lsc/crypto/sha256\n\nfn main():\n  print(1)\n"),
    ] {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("no-module-imports"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), source, "{name}");
    }
}

/// The `missing-import` guards: no
/// import where the package's name is the file's own (a parameter), bound
/// by an import (`as`), selected by one (`.{x as flags}`), or a capability
/// (`log`); the rule writes nothing and names no place.
#[test]
fn missing_import_leaves_a_name_the_file_binds() {
    for (name, source) in [
        ("a-parameter", "fn f(path: str) -> int: path.length()\n\nfn main():\n  print(f(\"x\"))\n"),
        (
            "bound-by-as",
            "import lsc/sha256 as testing\n\nfn main():\n  print(testing.sha256Hex(\"\".bytes()).length())\n",
        ),
        ("selected", "import lsc/testing.{expectEqual as flags}\n\nfn main():\n  print(flags.verbose)\n"),
        ("a-capability", "fn main[log]():\n  _ <= log.out(\"x\")\n"),
        // A tuning row, sha256-files#1|2: a name a failing import selects is
        // bound; that import's rewrite is no rule of this one's.
        (
            "selected-by-an-import-of-no-module",
            "import lsc/crypto.{sha256}\n\nfn main():\n  print(sha256.hex(\"a\".bytes()))\n",
        ),
    ] {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("missing-import"), "{name}: {}", text(&fix.stderr));
        assert!(
            !source_of(&dir).contains("import lsc/path\n")
                && !source_of(&dir).contains("import lsc/flags")
                && !source_of(&dir).contains("import lsc/log")
                && !source_of(&dir).contains("import lsc/sha256\n"),
            "{name}: {}",
            source_of(&dir)
        );
    }
}

/// `no-module-imports` reads an import's `as` name, and an import line's
/// trailing comment (`//` or a script's `#`) is no part of its path; a line
/// of more than one word is no import it reads.
#[test]
fn no_module_imports_reads_as_names_and_comments() {
    let cases = [
        ("as-read", "import lsc/strings as s\n\nfn main():\n  print(s.upper(\"a\"))\n", None),
        (
            "as-unread",
            "import lsc/strings as s\n\nfn main():\n  print(1)\n",
            Some("fn main():\n  print(1)\n"),
        ),
        (
            "slash-comment",
            "import lsc/strings // helpers\n\nfn main():\n  print(1)\n",
            Some("fn main():\n  print(1)\n"),
        ),
        (
            "hash-comment",
            "import lsc/strings  # helpers\n\nfn main():\n  print(1)\n",
            Some("fn main():\n  print(1)\n"),
        ),
        ("two-words", "import lsc/strings extra\n\nfn main():\n  print(1)\n", None),
    ];
    for (name, source, after) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stderr);
        match after {
            Some(after) => {
                assert!(said.contains("no-module-imports"), "{name}: {said}");
                assert_eq!(source_of(&dir), after, "{name}");
            }
            None => {
                assert!(!said.contains("no-module-imports"), "{name}: {said}");
                assert_eq!(source_of(&dir), source, "{name}");
            }
        }
    }
}

/// A field's or a method's name after `.` binds nothing: `r.path` beside
/// `path.base(...)` still gets `import lsc/path`, while a real binding of
/// `path` (a parameter) stops the rule even with such a field read in the
/// file.
#[test]
fn a_field_named_like_a_package_binds_nothing() {
    let before = "import lsc/url\n\nfn main():\n  r = url.parse(\"http://h/a/b\")\n  if r is ParseError: return\n  print(path.base(r.path))\n";
    let dir = workspace("field-read", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("missing-import"), "{}", text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "import lsc/path\nimport lsc/url\n\nfn main():\n  r = url.parse(\"http://h/a/b\")\n  if r is ParseError: return\n  print(path.base(r.path))\n"
    );
    assert_eq!(ran(&dir), "b\n");
    let bound = "import lsc/url\n\nfn f(path: str) -> str: path\n\nfn main():\n  r = url.parse(\"http://h/a/b\")\n  if r is ParseError: return\n  print(f(r.path))\n  print(path.base(\"a\"))\n";
    let dir = workspace("field-read-and-a-parameter", bound);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("missing-import"), "{}", text(&fix.stderr));
    assert_eq!(source_of(&dir), bound);
}

/// An import binds `X` by a plain selected name (`.{flags}`) and by its
/// path's last part (`import ./testing`): the rule writes no import of
/// `lsc/X` beside it.
#[test]
fn missing_import_leaves_a_name_an_import_selects_or_ends_with() {
    for (name, source) in [
        ("plain-selected", "import ./config.{flags}\n\nfn main():\n  print(flags.verbose)\n"),
        ("path-last-part", "import ./testing\n\nfn main():\n  print(testing.ready)\n"),
    ] {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("missing-import"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), source, "{name}");
    }
}

/// The blank line after dropped imports goes only where the line kept just
/// above them is blank or the file's start; under a kept import or a header
/// comment it stays.
#[test]
fn dropping_imports_keeps_one_blank_line_between_imports_and_code() {
    for (name, before, after) in [
        (
            "blank-above",
            "import lsc/sha256\n\nimport lsc/strings\n\nfn main():\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
            "import lsc/sha256\n\nfn main():\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
        ),
        (
            "import-above",
            "import lsc/sha256\nimport lsc/strings\n\nfn main():\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
            "import lsc/sha256\n\nfn main():\n  print(sha256.sha256Hex(\"\".bytes()).length())\n",
        ),
        (
            "header-above",
            "// A header.\nimport lsc/strings\n\nfn main():\n  print(1)\n",
            "// A header.\n\nfn main():\n  print(1)\n",
        ),
    ] {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(text(&fix.stderr).contains("no-module-imports"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), after, "{name}");
    }
}
