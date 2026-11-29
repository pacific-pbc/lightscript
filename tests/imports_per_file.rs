//! An import binds only in the file that writes it, while a module's items
//! stay visible in all its files (docs/p0-modules.md, Modules, item 6;
//! the import-scope design).
//! The cases are the decision's experiments e1 to e8, in a root folder of
//! several files, in an imported module and in a `--dep` package, natively
//! and on node, and `lsc fix`, which adds each import a file is missing.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A project of its own: its `.git` makes it the root `lsc fix` logs in
/// (`.lightscript/fix.log`), not the checkout that holds the test's folder.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("imports-per-file").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `args` in `dir`, with `lsc fix`'s log in the project, which
/// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env_remove("LSC_FIX_LOG")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `lsc run --dev` with `args` in a workspace of `files`, natively and,
/// where node is on PATH, on node: each prints `want` and exits 0.
fn runs(name: &str, files: &[(&str, &str)], args: &[&str], want: &str) {
    let dir = workspace(name, files);
    let mut native = vec!["run", "--dev"];
    native.extend(args);
    let output = lsc(&dir, &native);
    assert!(output.status.success(), "{name}:\n{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), want, "{name}");
    if node_available() {
        let mut node = vec!["run", "--dev", "--target", "node"];
        node.extend(args);
        let output = lsc(&dir, &node);
        assert!(output.status.success(), "{name}: node:\n{}", text(&output.stderr));
        assert_eq!(text(&output.stdout), want, "{name}: node");
    }
}

/// `lsc check --dev` with `args` fails with exactly `want` on standard
/// error, natively and for node.
fn fails(name: &str, files: &[(&str, &str)], args: &[&str], want: &str) -> PathBuf {
    let dir = workspace(name, files);
    for target in ["native", "node"] {
        let mut check = vec!["check", "--dev"];
        if target == "node" {
            check.extend(["--target", "node"]);
        }
        check.extend(args);
        let output = lsc(&dir, &check);
        assert!(!output.status.success(), "{name}: {target}: expected an error");
        assert_eq!(after_fix_line(&text(&output.stderr)), want, "{name}: {target}");
    }
    dir
}

#[path = "support/fix_first_line.rs"]
mod fix_first_line;
use fix_first_line::after_fix_line;

const CREDS: (&str, &str) = (
    "src/creds/creds.lsc",
    "pub struct Token:\n  value: int in 0..50\n\npub fn token() -> int in 0..50:\n  42\n",
);

/// The help under the first error of each case, and the topic line.
const HELP: &str = "  help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing\n\
     the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n";

/// The line an error in a dependency's folder gets, between the help under
/// the error and the topic line: the automatic fix does not write that folder,
/// so the line names the folder to run `lsc fix` on.
const HINT: &str = "  help: the automatic fix writes only the program's own folder; to repair the error in `kit`, run `lsc fix kit`\n";
const HELP_BEFORE_HINT: &str = "  help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing\n";
const HELP_AFTER_HINT: &str =
    "the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n";

/// e1: two files of one folder each import the module they use. Before,
/// the second import was `` `creds` is already a name in this module ``.
#[test]
fn two_files_may_each_import_the_same_module() {
    runs(
        "e1",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(creds.token())\n  print(helper())\n"),
            ("src/other.lsc", "import creds\n\nfn helper() -> int in 0..100:\n  creds.token() + 1\n"),
            CREDS,
        ],
        &["src"],
        "42\n43\n",
    );
}

/// e2: a use of a module that only another file imports names that file
/// and the line to add, at the use.
#[test]
fn a_use_of_another_files_import_is_an_error_that_names_the_line_to_add() {
    fails(
        "e2",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(helper())\n"),
            ("src/other.lsc", "fn helper() -> int in 0..50:\n  creds.token()\n"),
            CREDS,
        ],
        &["src"],
        &format!(
            "src/other.lsc:2:3: error: `creds` is imported in `src/main.lsc`, not in this file: add `import creds` at the top of this file\n{HELP}"
        ),
    );
}

/// e3: a module's items are names in all its files, so an import may not
/// take the name of another file's function.
#[test]
fn an_import_may_not_take_the_name_of_another_files_item() {
    fails(
        "e3",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(creds.token())\n"),
            ("src/other.lsc", "fn creds() -> int:\n  1\n"),
            CREDS,
        ],
        &["src"],
        "src/main.lsc:1:1: error: `creds` is already a name in this module: import it with `as` and another name\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n",
    );
}

/// e4: the same import twice in one file is still an error, with its own
/// message; and two imports of one name in one file.
#[test]
fn the_same_import_twice_in_one_file_is_an_error() {
    fails(
        "e4",
        &[("src/main.lsc", "import creds\nimport creds\n\nfn main[log]():\n  print(creds.token())\n"), CREDS],
        &["src"],
        "src/main.lsc:2:1: error: `creds` is already imported in this file: remove this import\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n",
    );
    fails(
        "e4-items",
        &[
            (
                "src/main.lsc",
                "import creds.{token}\nimport creds.{token}\n\nfn main[log]():\n  print(token())\n",
            ),
            CREDS,
        ],
        &["src"],
        "src/main.lsc:2:15: error: `token` is already imported in this file: remove this import\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n",
    );
    fails(
        "e4-other",
        &[
            ("src/main.lsc", "import creds\nimport x/creds\n\nfn main[log]():\n  print(creds.token())\n"),
            ("src/x/creds/c.lsc", "pub fn token() -> int:\n  1\n"),
            CREDS,
        ],
        &["src"],
        "src/main.lsc:2:1: error: `creds` is already a name in this file: import it with `as` and another name\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n",
    );
}

/// e5: a file that imports the module under another name does not get the
/// other file's name for it.
#[test]
fn a_renamed_import_binds_only_its_own_name() {
    fails(
        "e5",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(helper())\n"),
            (
                "src/other.lsc",
                "import creds as c2\n\nfn helper() -> int in 0..50:\n  print(c2.token())\n  creds.token()\n",
            ),
            CREDS,
        ],
        &["src"],
        &format!(
            "src/other.lsc:5:3: error: `creds` is imported in `src/main.lsc`, not in this file: add `import creds` at the top of this file\n{HELP}"
        ),
    );
}

/// e6: an item imported by name binds only in its file too.
#[test]
fn an_item_imported_by_name_binds_only_in_its_file() {
    fails(
        "e6",
        &[
            ("src/main.lsc", "import creds.{token}\n\nfn main[log]():\n  print(helper())\n"),
            ("src/other.lsc", "fn helper() -> int in 0..50:\n  token()\n"),
            CREDS,
        ],
        &["src"],
        &format!(
            "src/other.lsc:2:3: error: `token` is imported in `src/main.lsc`, not in this file: add `import creds.{{token}}` at the top of this file\n{HELP}"
        ),
    );
}

/// e7: a local may take the name of another file's import (4A).
#[test]
fn a_local_may_take_the_name_of_another_files_import() {
    runs(
        "e7",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(creds.token())\n  print(helper())\n"),
            ("src/other.lsc", "fn helper() -> int:\n  creds = 3\n  creds\n"),
            CREDS,
        ],
        &["src"],
        "42\n3\n",
    );
}

/// e8: an imported module's files each import what they use; one that
/// does not is an error in that file.
#[test]
fn an_imported_modules_files_each_import_what_they_use() {
    let chat = |b: &'static str| {
        [
            ("src/main.lsc", "import chat\n\nfn main[log]():\n  print(chat.a() + chat.b())\n"),
            ("src/chat/a.lsc", "import creds\n\npub fn a() -> int in 0..50:\n  creds.token()\n"),
            ("src/chat/b.lsc", b),
            CREDS,
        ]
    };
    runs("e8", &chat("import creds\n\npub fn b() -> int in 0..50:\n  creds.token()\n"), &["src"], "84\n");
    fails(
        "e8-missing",
        &chat("pub fn b() -> int in 0..50:\n  t = creds.Token(value: 7)\n  t.value\n"),
        &["src"],
        &format!(
            "src/chat/b.lsc:2:7: error: `creds` is imported in `src/chat/a.lsc`, not in this file: add `import creds` at the top of this file\n{HELP}"
        ),
    );
}

/// A `--dep` package's module of several files: each file imports what it
/// uses, a module of its own package or of another dependency.
#[test]
fn a_dependency_packages_files_each_import_what_they_use() {
    let files = |b: &'static str| {
        [
            ("app/main.lsc", "import kit/chat\n\nfn main[log]():\n  print(chat.a() + chat.b())\n"),
            ("kit/chat/a.lsc", "import creds\n\npub fn a() -> int in 0..50:\n  creds.token()\n"),
            ("kit/chat/b.lsc", b),
            ("kit/creds/creds.lsc", "pub fn token() -> int in 0..50:\n  21\n"),
        ]
    };
    runs(
        "dep",
        &files("import creds\n\npub fn b() -> int in 0..50:\n  creds.token()\n"),
        &["app", "--dep", "kit=kit"],
        "42\n",
    );
    fails(
        "dep-missing",
        &files("pub fn b() -> int in 0..50:\n  creds.token()\n"),
        &["app", "--dep", "kit=kit"],
        &format!(
            "kit/chat/b.lsc:2:3: error: `creds` is imported in `kit/chat/a.lsc`, not in this file: add `import creds` at the top of this file\n{HELP_BEFORE_HINT}{HINT}{HELP_AFTER_HINT}"
        ),
    );
}

/// The root module given as several files on the command line, not as a
/// folder: the same rule.
#[test]
fn the_root_modules_files_each_import_what_they_use() {
    let dir = fails(
        "root-files",
        &[
            ("main.lsc", "import creds\n\nfn main[log]():\n  print(helper())\n"),
            ("other.lsc", "fn helper() -> int in 0..50:\n  creds.token()\n"),
            ("creds/creds.lsc", CREDS.1),
        ],
        &["main.lsc", "other.lsc"],
        &format!(
            "other.lsc:2:3: error: `creds` is imported in `main.lsc`, not in this file: add `import creds` at the top of this file\n{HELP}"
        ),
    );
    let fixed = lsc(&dir, &["fix", "main.lsc", "other.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "other.lsc"), "import creds\n\nfn helper() -> int in 0..50:\n  creds.token()\n");
    let ran = lsc(&dir, &["run", "--dev", "main.lsc", "other.lsc"]);
    assert_eq!(text(&ran.stdout), "42\n", "{}", text(&ran.stderr));
}

/// One error for each file and name, at its first use, in source order:
/// the first with its help, the others after it.
#[test]
fn each_file_and_name_is_reported_once() {
    fails(
        "several",
        &[
            ("src/main.lsc", "import creds\nimport creds.{Token}\n\nfn main[log]():\n  print(b() + c())\n"),
            ("src/b.lsc", "fn b() -> int in 0..50:\n  t = Token(value: creds.token() / 2)\n  t.value\n"),
            (
                "src/c.lsc",
                "fn c() -> int in 0..30:\n  x = creds.token() / 2\n  y = creds.token() / 3\n  x - y\n",
            ),
            CREDS,
        ],
        &["src"],
        "src/b.lsc:2:7: error: `Token` is imported in `src/main.lsc`, not in this file: add `import creds.{Token}` at the top of this file\n  \
         help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing\n\
         src/b.lsc:2:20: error: `creds` is imported in `src/main.lsc`, not in this file: add `import creds` at the top of this file\n\
         src/c.lsc:2:7: error: `creds` is imported in `src/main.lsc`, not in this file: add `import creds` at the top of this file\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n",
    );
}

/// A library name, as `TimedOutError`, that one file imports by name from a
/// module of the program: the module's item may not take the built-in name
/// `lsc fix` first adds the import that another file's bare
/// use is missing, which binds that use to the module's item, as it did
/// before the rename, and then renames the item with every use, both
/// files' included. The bare use is never the built-in in silence.
#[test]
fn a_built_in_name_another_file_imports_is_no_silent_built_in() {
    let files = [
        (
            "src/main.lsc",
            "import late.{TimedOutError}\n\nfn main[log]():\n  print(TimedOutError(after_ms: 3).after_ms)\n  print(wait())\n",
        ),
        ("src/other.lsc", "fn wait() -> int:\n  t = TimedOutError(after_ms: 4)\n  t.after_ms\n"),
        ("src/late/late.lsc", "pub struct TimedOutError:\n  after_ms: int\n"),
    ];
    let dir = fails(
        "shadow",
        &files,
        &["src"],
        "src/late/late.lsc:1:5: error: `TimedOutError` is a built-in name, so your `struct TimedOutError` cannot take it: rename yours\n  \
         help: the built-in `TimedOutError` is an error struct with the fields `message: str` and `path: str | null`\n  \
         help: `lsc fix` renames yours to `MyTimedOutError`, with a number after it where that name is taken, and every use of it; a local or a parameter may still take a built-in name (`lsc doc names`)\n\
         the language reference on this error: `lsc doc names`; all topics: `lsc doc`\n",
    );
    let output = lsc(&dir, &["fix", "src"]);
    assert!(output.status.success(), "shadow: lsc fix:\n{}", text(&output.stderr));
    assert_eq!(read(&dir, "src/late/late.lsc"), "pub struct MyTimedOutError:\n  after_ms: int\n");
    let other = read(&dir, "src/other.lsc");
    assert!(
        other.contains("import late.{MyTimedOutError}\n")
            && other.contains("t = MyTimedOutError(after_ms: 4)\n"),
        "shadow: src/other.lsc after lsc fix:\n{other}"
    );
    let node = node_available();
    for args in [&["run", "--dev", "src"][..], &["run", "--dev", "--target", "node", "src"][..]] {
        if args.len() > 3 && !node {
            continue;
        }
        let run = lsc(&dir, args);
        assert!(run.status.success(), "shadow: {args:?}:\n{}", text(&run.stderr));
        assert_eq!(text(&run.stdout), "3\n4\n", "shadow: {args:?}");
    }
}

/// `lsc fix` adds each missing import at the top of its file, in the
/// file's style, and the program then runs; `--check` says what it would
/// do and writes nothing.
#[test]
fn lsc_fix_adds_the_imports_each_file_is_missing() {
    let dir = workspace(
        "fix",
        &[
            (
                "src/main.lsc",
                "import creds\nimport creds.{token}\n\nfn main[log]():\n  print(a() + b() + c())\n  print(token())\n",
            ),
            // A heading comment stays first.
            ("src/a.lsc", "// The a part.\n\nfn a() -> int in 0..50:\n  creds.token() / 2\n"),
            // A sorted block takes the new line at its place.
            (
                "src/b.lsc",
                "import alpha\nimport delta\n\nfn b() -> int in 0..50:\n  token() / 4 + alpha.one() + delta.zero()\n",
            ),
            // Imports out of order: the new one goes after the last.
            (
                "src/c.lsc",
                "import delta\nimport alpha\n\nfn c() -> int in 0..30:\n  creds.token() / 8 + alpha.one() + delta.zero()\n",
            ),
            ("src/alpha/a.lsc", "pub fn one() -> int in 0..5:\n  1\n"),
            ("src/delta/d.lsc", "pub fn zero() -> int in 0..5:\n  0\n"),
            CREDS,
        ],
    );
    let check = lsc(&dir, &["fix", "--check", "src"]);
    assert!(!check.status.success(), "--check: {}", text(&check.stderr));
    assert!(
        text(&check.stderr).contains(
            "lsc fix: would add 3 imports to 3 files: an import applies only in the file that writes it"
        ),
        "{}",
        text(&check.stderr)
    );
    assert!(read(&dir, "src/a.lsc").starts_with("// The a part.\n\nfn a()"));
    let fixed = lsc(&dir, &["fix", "src"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(
        text(&fixed.stderr).contains(
            "lsc fix: added 3 imports to 3 files: an import applies only in the file that writes it"
        ),
        "{}",
        text(&fixed.stderr)
    );
    assert_eq!(
        read(&dir, "src/a.lsc"),
        "// The a part.\n\nimport creds\n\nfn a() -> int in 0..50:\n  creds.token() / 2\n"
    );
    assert!(
        read(&dir, "src/b.lsc").starts_with("import alpha\nimport creds.{token}\nimport delta\n\nfn b()")
    );
    assert!(read(&dir, "src/c.lsc").starts_with("import delta\nimport alpha\nimport creds\n\nfn c()"));
    let ran = lsc(&dir, &["run", "--dev", "src"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "38\n42\n");
    // A second run finds nothing to add, and `lsc fmt` keeps the files.
    let again = lsc(&dir, &["fix", "--check", "src"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    let fmt = lsc(&dir, &["fmt", "--check", "src"]);
    assert!(fmt.status.success(), "{}", text(&fmt.stderr));
}

/// `lsc fmt --write` on a folder whose files each import what they use.
#[test]
fn lsc_fmt_formats_each_file_with_its_own_imports() {
    let dir = workspace(
        "fmt",
        &[
            ("src/main.lsc", "import creds\nfn main[log]():\n  print(creds.token()+helper())\n"),
            ("src/other.lsc", "import creds\nfn helper() -> int in 0..50:\n  creds.token()\n"),
            CREDS,
        ],
    );
    let output = lsc(&dir, &["fmt", "--write", "src"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        read(&dir, "src/main.lsc"),
        "import creds\n\nfn main[log]():\n  print(creds.token() + helper())\n"
    );
    assert_eq!(
        read(&dir, "src/other.lsc"),
        "import creds\n\nfn helper() -> int in 0..50:\n  creds.token()\n"
    );
}

/// `lsc fix <package>` reaches the modules of the package that its root
/// does not import, as a library's, which only another package imports and
/// whose `lsc fix` does not write them (`dependency; not written`).
#[test]
fn lsc_fix_of_a_package_reaches_the_modules_its_root_does_not_import() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let dir = workspace(
        "package",
        &[
            ("kit/package.lsc", manifest),
            ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
            ("kit/chat/a.lsc", "import creds\n\npub fn a() -> int in 0..50:\n  creds.token()\n"),
            ("kit/chat/b.lsc", "pub fn b() -> int in 0..50:\n  creds.token()\n"),
            ("kit/creds/c.lsc", "pub fn token() -> int in 0..50:\n  21\n"),
            // A folder of programs that each have a `main` is no module:
            // it is left as it is, and a line says so.
            ("kit/tools/one.lsc", "fn main[log]():\n  print(1)\n"),
            ("kit/tools/two.lsc", "fn main[log]():\n  print(2)\n"),
        ],
    );
    let check = lsc(&dir, &["fix", "--check", "kit"]);
    assert_eq!(
        text(&check.stderr),
        "kit/chat/b.lsc: would fix\n\
         lsc fix: left `kit/tools` as it is: it is a folder of 2 programs, each with its own `fn main`; run `lsc fix` on each program, as `lsc fix kit/tools/one.lsc`\n\
         lsc fix: would add 1 import to 1 file: an import applies only in the file that writes it\n\
         kit/chat/b.lsc:1:  [per-file-imports]\n\
         \x20 + import creds\n\
         \x20 +\n\
         lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote\n\
         lsc fix: would make 1 edit in 1 file; check only, so no files or logs were written\n"
    );
    let fixed = lsc(&dir, &["fix", "kit"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "kit/chat/b.lsc"),
        "import creds\n\npub fn b() -> int in 0..50:\n  creds.token()\n"
    );
    assert_eq!(read(&dir, "kit/tools/one.lsc"), "fn main[log]():\n  print(1)\n");
    let again = lsc(&dir, &["fix", "--check", "kit"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
}

/// Two files may import different modules under one name. A third file
/// that uses the name with no import of its own gets an error that lists
/// every file that imports it, natively and for node, and `lsc fix`, which
/// cannot tell which module the file means, writes nothing and says so.
#[test]
fn a_name_that_files_import_from_different_modules_is_left_to_the_writer() {
    let files = [
        ("src/main.lsc", "import x/creds\n\nfn main[log]():\n  print(creds.token() + fromB() + fromC())\n"),
        ("src/b.lsc", "import y/creds\n\nfn fromB() -> int in 0..50:\n  creds.token()\n"),
        ("src/c.lsc", "fn fromC() -> int in 0..50:\n  creds.token()\n"),
        ("src/x/creds/c.lsc", "pub fn token() -> int in 0..50:\n  1\n"),
        ("src/y/creds/c.lsc", "pub fn token() -> int in 0..50:\n  2\n"),
    ];
    let error = "src/c.lsc:2:3: error: `creds` is imported from different modules in `src/b.lsc` (`import y/creds`) and `src/main.lsc` (`import x/creds`), not in this file: add the one this file means at its top\n  \
                 help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing, but cannot choose between the modules other files import under one name\n";
    let dir = fails(
        "different",
        &files,
        &["src"],
        &format!("{error}the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n"),
    );
    // `lsc fix` can't choose here, so the check names no `lsc fix` command
    // above the error (compiler/lsc2/tool_output.lsc, `fixRepairsHelp`).
    let check = lsc(&dir, &["check", "--dev", "src"]);
    assert!(text(&check.stderr).starts_with("src/c.lsc:2:3: error: "), "{}", text(&check.stderr));
    for args in [&["fix", "--check", "src"][..], &["fix", "src"]] {
        let fixed = lsc(&dir, args);
        assert!(!fixed.status.success(), "{args:?}");
        assert_eq!(
            text(&fixed.stderr),
            format!(
                "{error}lsc fix: wrote nothing: other files of the module import these names from different modules, and lsc fix cannot choose one; add the import each file means, then run `lsc fix` again\n"
            ),
            "{args:?}"
        );
    }
    for (path, written) in files {
        assert_eq!(read(&dir, path), written, "{path}");
    }
    // With the import it means, the program runs.
    let c = ("src/c.lsc", "import y/creds\n\nfn fromC() -> int in 0..50:\n  creds.token()\n");
    runs("different-fixed", &[files[0], files[1], c, files[3], files[4]], &["src"], "5\n");
}

/// Where any name of the error is imported from different modules, and not
/// only the first, the help says that `lsc fix` cannot choose: it then adds
/// no import at all, not even the ones it could.
#[test]
fn the_help_says_lsc_fix_cannot_choose_when_any_name_is_ambiguous() {
    let files = [
        (
            "src/main.lsc",
            "import tools\nimport x/creds\n\nfn main[log]():\n  print(creds.token() + fromB() + fromC() + fromD())\n",
        ),
        ("src/b.lsc", "import y/creds\n\nfn fromB() -> int in 0..50:\n  creds.token()\n"),
        ("src/c.lsc", "fn fromC() -> int in 0..9:\n  tools.one()\n"),
        ("src/d.lsc", "fn fromD() -> int in 0..50:\n  creds.token()\n"),
        ("src/tools/t.lsc", "pub fn one() -> int in 0..9:\n  1\n"),
        ("src/x/creds/c.lsc", "pub fn token() -> int in 0..50:\n  1\n"),
        ("src/y/creds/c.lsc", "pub fn token() -> int in 0..50:\n  2\n"),
    ];
    let ambiguous = "src/d.lsc:2:3: error: `creds` is imported from different modules in `src/b.lsc` (`import y/creds`) and `src/main.lsc` (`import x/creds`), not in this file: add the one this file means at its top\n";
    let help = "  help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing, but cannot choose between the modules other files import under one name\n";
    let dir = fails(
        "mixed",
        &files,
        &["src"],
        &format!(
            "src/c.lsc:2:3: error: `tools` is imported in `src/main.lsc`, not in this file: add `import tools` at the top of this file\n\
             {help}{ambiguous}the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n"
        ),
    );
    let fixed = lsc(&dir, &["fix", "src"]);
    assert!(!fixed.status.success());
    assert_eq!(
        text(&fixed.stderr),
        format!(
            "{ambiguous}{help}lsc fix: wrote nothing: other files of the module import these names from different modules, and lsc fix cannot choose one; add the import each file means, then run `lsc fix` again\n"
        )
    );
    for (path, written) in files {
        assert_eq!(read(&dir, path), written, "{path}");
    }
    // With the import `d.lsc` means, `lsc fix` adds `c.lsc`'s.
    std::fs::write(dir.join("src/d.lsc"), format!("import x/creds\n\n{}", files[3].1)).unwrap();
    let fixed = lsc(&dir, &["fix", "src"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "src/c.lsc"), format!("import tools\n\n{}", files[2].1));
    let ran = lsc(&dir, &["run", "--dev", "src"]);
    assert_eq!(text(&ran.stdout), "5\n", "{}", text(&ran.stderr));
}

/// An empty file starts on the line of the file after it in the joined
/// program; `lsc fix` gives it nothing, and gives the file after it what it
/// uses.
#[test]
fn lsc_fix_leaves_an_empty_file_empty() {
    let dir = workspace(
        "empty",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(creds.token() + b())\n"),
            ("src/a_empty.lsc", ""),
            ("src/b.lsc", "fn b() -> int in 0..50:\n  creds.token()\n"),
            CREDS,
        ],
    );
    let fixed = lsc(&dir, &["fix", "src"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        text(&fixed.stderr),
        "lsc fix: added 1 import to 1 file: an import applies only in the file that writes it\n\
         lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote\n\
         lsc fix: made 1 edit in 1 file; each edit is in .lightscript/fix.log\n"
    );
    assert_eq!(read(&dir, "src/a_empty.lsc"), "");
    assert_eq!(read(&dir, "src/b.lsc"), "import creds\n\nfn b() -> int in 0..50:\n  creds.token()\n");
    let ran = lsc(&dir, &["run", "--dev", "src"]);
    assert_eq!(text(&ran.stdout), "84\n", "{}", text(&ran.stderr));
}

/// `lsc fix` changes only the lines it adds: in a file whose lines end in
/// `\r\n`, each line keeps its break, and the new ones take it too.
#[test]
fn lsc_fix_keeps_a_files_line_breaks() {
    let dir = workspace(
        "crlf",
        &[
            ("src/main.lsc", "import creds\n\nfn main[log]():\n  print(creds.token() + helper())\n"),
            ("src/other.lsc", "// helper file\r\n\r\nfn helper() -> int in 0..50:\r\n  creds.token()\r\n"),
            CREDS,
        ],
    );
    let fixed = lsc(&dir, &["fix", "src"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "src/other.lsc"),
        "// helper file\r\n\r\nimport creds\r\n\r\nfn helper() -> int in 0..50:\r\n  creds.token()\r\n"
    );
    assert_eq!(
        read(&dir, "src/main.lsc"),
        "import creds\n\nfn main[log]():\n  print(creds.token() + helper())\n"
    );
}

/// `lsc fix <package>` leaves alone a module that it reaches as one its
/// root does not import, where files import one name from different
/// modules, and still gives the package's other modules their imports.
#[test]
fn lsc_fix_of_a_package_leaves_a_module_with_different_imports_alone() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let files = [
        ("kit/package.lsc", manifest),
        ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
        ("kit/chat/a.lsc", "import x/creds\n\npub fn a() -> int in 0..50:\n  creds.token()\n"),
        ("kit/chat/b.lsc", "import y/creds\n\npub fn b() -> int in 0..50:\n  creds.token()\n"),
        ("kit/chat/c.lsc", "pub fn c() -> int in 0..50:\n  creds.token()\n"),
        ("kit/x/creds/c.lsc", "pub fn token() -> int in 0..50:\n  1\n"),
        ("kit/y/creds/c.lsc", "pub fn token() -> int in 0..50:\n  2\n"),
        ("kit/other/o1.lsc", "import x/creds\n\npub fn o() -> int in 0..50:\n  creds.token()\n"),
        ("kit/other/o2.lsc", "pub fn p() -> int in 0..50:\n  creds.token()\n"),
    ];
    let dir = workspace("package-different", &files);
    let fixed = lsc(&dir, &["fix", "kit"]);
    assert!(!fixed.status.success());
    assert_eq!(
        text(&fixed.stderr),
        "kit/chat/c.lsc:2:3: error: `creds` is imported from different modules in `kit/chat/a.lsc` (`import x/creds`) and `kit/chat/b.lsc` (`import y/creds`), not in this file: add the one this file means at its top\n  \
         help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing, but cannot choose between the modules other files import under one name\n\
         lsc fix: left `kit/chat` as it is: other files of the module import these names from different modules, and lsc fix cannot choose one; add the import each file means, then run `lsc fix` again\n\
         lsc fix: added 1 import to 1 file: an import applies only in the file that writes it\n\
         lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote\n\
         lsc fix: made 1 edit in 1 file; each edit is in .lightscript/fix.log\n"
    );
    assert_eq!(read(&dir, "kit/chat/c.lsc"), files[4].1);
    assert_eq!(read(&dir, "kit/other/o2.lsc"), format!("import x/creds\n\n{}", files[8].1));
}

/// A test file that uses a module only another file of its folder imports:
/// `lsc fix` adds the import at its top, as for any file. The import moves
/// the test's line, which the test runner's `main` passes as each test's
/// place: its call of `test$place()`, which calls `callerLocation()`, gets
/// the call's own `file:line` as a hidden last argument (modules.lsc,
/// `callerArg`), and the proof that the imports leave the program it was
/// compares that string without its line (fix_imports.lsc, `fxNodeShape`).
/// Before, `lsc fix` stood aside there with "lsc does not support a
/// program whose files `lsc fix` gives the imports they use ..." and no
/// file or import (Office's cloudpending, Nov 22).
#[test]
fn a_test_files_missing_import_is_added() {
    let test = "describe \"rules\":\n  it \"calls one\":\n    check(rulecall.one() == 1)!\n\nfn check(ok: bool) -> null | Failed:\n  if ok: return null\n  Failed(message: \"no\")\n\nerror struct Failed:\n  message: str\n";
    let dir = workspace(
        "test-file-import",
        &[
            ("pend/pend.lsc", "import rulecall\n\npub fn go() -> int:\n  rulecall.one()\n"),
            ("pend/terminal.test.lsc", test),
            ("pend/rulecall/rulecall.lsc", "pub fn one() -> int:\n  1\n"),
        ],
    );
    let check = lsc(&dir, &["check", "--tests", "pend/"]);
    assert!(
        text(&check.stderr).contains("add `import rulecall` at the top of this file"),
        "{}",
        text(&check.stderr)
    );
    let fixed = lsc(&dir, &["fix", "pend/"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "pend/terminal.test.lsc"), format!("import rulecall\n\n{test}"));
    let again = lsc(&dir, &["check", "--tests", "pend/"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    let tested = lsc(&dir, &["test", "pend/"]);
    assert!(tested.status.success(), "{}{}", text(&tested.stdout), text(&tested.stderr));
}

/// The same, in a test file that already imports and calls `expectEqual`,
/// which reports where it is called from, so each of its calls gets a
/// hidden place too, which the added import moves (Office's cloudpending's
/// terminal.test.lsc, Nov 22).
#[test]
fn a_test_files_missing_import_is_added_beside_its_expectations() {
    let test = "import lsc/testing.{expectEqual}\n\ndescribe \"rules\":\n  it \"calls one\":\n    expectEqual(rulecall.one(), 1)!\n";
    let dir = workspace(
        "test-file-import-expect",
        &[
            ("pend/pend.lsc", "import rulecall\n\npub fn go() -> int:\n  rulecall.one()\n"),
            ("pend/terminal.test.lsc", test),
            ("pend/rulecall/rulecall.lsc", "pub fn one() -> int:\n  1\n"),
        ],
    );
    let fixed = lsc(&dir, &["fix", "pend/"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "pend/terminal.test.lsc"),
        test.replace(
            "import lsc/testing.{expectEqual}\n",
            "import lsc/testing.{expectEqual}\nimport rulecall\n"
        )
    );
    let again = lsc(&dir, &["check", "--tests", "pend/"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    let tested = lsc(&dir, &["test", "pend/"]);
    assert!(tested.status.success(), "{}{}", text(&tested.stdout), text(&tested.stderr));
}
