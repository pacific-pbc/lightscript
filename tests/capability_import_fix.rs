//! `lsc fix`'s `capability-imports` rule (compiler/lsc2/fix_syntax.lsc,
//! `fxCapabilityImports`): a top-level `import <capability>` or
//! `import lsc/<capability>`, which never links, goes, so `lsc fix` no
//! longer stops at the modules' link (4 of 20 `lsc fix`
//! samples of Nov 23); the `held-capability` rule then lists the capability
//! in the function that uses it, and the program builds and runs. It
//! leaves `import lsc/log`, a package lsc carries, and an `import` line
//! inside a string.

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
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory (a project root) holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("capability-import")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc writes to standard output.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).stdin(std::process::Stdio::null()).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

/// `import fs` and `import lsc/stdio`, both capabilities: `lsc fix` drops
/// both lines, keeps `import lsc/json`, lists `fs.read` (what it uses) in `main`, and the
/// program runs.
#[test]
fn lsc_fix_drops_capability_imports_and_lists_the_capability() {
    let source = "import fs\nimport lsc/stdio\nimport lsc/json\n\nfn main[log]():\n  there <= fs.exists(\".\")\n  if there is bool: _ <= log.out(f'${there}')\n  _ <= log.out(json.quote(\"a\"))\n";
    let dir = workspace("fs", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "it checked before the fix");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("capability-imports"), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(!after.contains("import fs") && !after.contains("import lsc/stdio"), "{after}");
    assert!(after.contains("import lsc/json"), "{after}");
    assert!(after.contains("fn main[log, fs.read]():"), "{after}");
    assert_eq!(ran(&dir), "true\n\"a\"\n");
}

/// An import that is no capability's, as `import lsc/strings`, is not this
/// rule's: where the file reads it (so `no-module-imports` leaves it too),
/// `lsc fix` leaves it, and stops where it did.
#[test]
fn lsc_fix_leaves_an_import_that_names_no_capability() {
    let source = "import lsc/strings\n\nfn main[log]():\n  _ <= log.out(strings.upper(\"x\"))\n";
    let dir = workspace("strings", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// `import lsc/log` names lsc's logging package, not the capability: the
/// rule leaves it, and in a file that reads an item of the package the
/// import keeps its own error, whose help names `as logger`. A file that reads only the capability loses the import to
/// `log-capability-import` instead (tests/fix_habits.rs).
#[test]
fn lsc_fix_leaves_import_lsc_log() {
    let source = "import lsc/log\n\nfn main[log]():\n  await log.new().info(\"x\")\n  _ <= log.out(\"x\")\n";
    let dir = workspace("lsc-log", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{said}");
    assert!(!said.contains("capability-imports"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(text(&check.stderr).contains("as logger"), "{}", text(&check.stderr));
}

/// A line `import fs` inside a multiline string, at its first column, is
/// the string's text: the rule reads the lexer's tokens, so it leaves the
/// string as it is while it drops the real import above it.
#[test]
fn lsc_fix_leaves_an_import_line_inside_a_string() {
    let source = "import fs\n\nfn main[log]():\n  t = \"\nimport fs\nkept\n  \"\n  there <= fs.exists(\".\")\n  if there is bool: _ <= log.out(t.trim())\n";
    let dir = workspace("in-string", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(!after.starts_with("import fs"), "{after}");
    assert!(after.contains("\nimport fs\nkept\n"), "the string lost its line:\n{after}");
    assert_eq!(ran(&dir), "import fs\nkept\n");
}

/// `import fs // note` and `import fs # note`: the rule drops the import
/// and keeps its comment on the line, and the program runs (`#` is a
/// comment too).
#[test]
fn lsc_fix_drops_a_capability_import_with_a_comment_and_keeps_the_comment() {
    for (name, mark) in [("slashes", "//"), ("hash", "#")] {
        let source = format!(
            "import fs {mark} read the folder\n\nfn main[log]():\n  there <= fs.exists(\".\")\n  if there is bool: _ <= log.out(f'${{there}}')\n"
        );
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let stderr = text(&check.stderr);
        assert!(stderr.contains("`lsc fix <file>` makes this edit"), "{mark}:\n{stderr}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        assert!(fix.status.success(), "{mark}: {said}");
        let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(after.starts_with(&format!("{mark} read the folder\n")), "{mark}:\n{after}");
        assert!(!after.contains("import fs"), "{mark}:\n{after}");
        assert_eq!(ran(&dir), "true\n", "{mark}");
    }
}

/// `import lsc/stdio` in the second file of a module of two files, whose
/// lines take line slots: its help still says `lsc fix` makes the edit,
/// which the rule does, rather than reading some other line.
#[test]
fn a_capability_import_in_a_module_s_second_file_keeps_the_fix_promise() {
    let dir = workspace("two-files", "import m\n\nfn main():\n  print(m.one())\n");
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("m/a.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    std::fs::write(dir.join("m/b.lsc"), "\n\n\nimport lsc/stdio\n\npub fn two() -> int:\n  2\n").unwrap();
    let check = lsc(&dir, &["check", "main.lsc"]);
    let stderr = text(&check.stderr);
    assert!(!check.status.success(), "it checked:\n{stderr}");
    assert!(stderr.contains("`stdio` is a capability"), "{stderr}");
    assert!(stderr.contains("`lsc fix <file>` makes this edit"), "{stderr}");
    assert!(!stderr.contains("`lsc fix` leaves"), "{stderr}");
}

/// `import stdio as io` and `import lsc/stdio/x` bind a name the program
/// reads: the rule leaves both, and the help says `lsc fix` leaves them, so
/// no first line promises a repair.
#[test]
fn lsc_fix_leaves_an_aliased_or_longer_capability_import_and_says_so() {
    for (name, line) in [("alias", "import stdio as io"), ("path", "import lsc/stdio/x")] {
        let source = format!("{line}\n\nfn main():\n  print(1)\n");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let stderr = text(&check.stderr);
        assert!(!check.status.success(), "{line}: it checked");
        assert!(stderr.contains("`lsc fix` leaves an import with `as`"), "{line}:\n{stderr}");
        assert!(!stderr.contains("makes this edit"), "{line}:\n{stderr}");
        assert!(!stderr.lines().next().is_some_and(|l| l.starts_with("`lsc fix ")), "{line}:\n{stderr}");
        let _ = lsc(&dir, &["fix", "main.lsc"]);
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{line}");
    }
}
