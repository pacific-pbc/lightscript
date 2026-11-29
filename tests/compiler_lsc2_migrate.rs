//! `lsc2 migrate`, stage A (compiler/lsc2/
//! migrate.lsc): lsc's command, record and report, with no rule.
//!
//! lsc2's departures from lsc, each checked against lsc2's own
//! text: `--list`'s table and note, the refusal of a migration
//! that is due, and the sets lsc2 fails or stands aside at, where lsc
//! would change or check files that lsc2 does not yet. None of
//! them records the project. A folder's test files, which lsc checks, lsc2
//! checks too, except a package's. The comparisons with `lsc
//! migrate`, and the checks that read src/migrate.rs, went with the Rust
//! lsc.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

/// The record's file name.
const RECORD: &str = "lightscript.migrated";

/// What lsc2 prints on standard error after `--list`.
const LIST_NOTE: &str =
    "lsc migrate: this lsc makes none of these rules: lsc's last Rust release, lsc-89a37e35, makes them\n";

const MAIN: &str = "fn main[log]():\n  _ <= log.out(\"hi\")\n";

const PACKAGE: &str = "Package(\n  name: \"me/lib\"\n  version: \"0.1.0\"\n)\n";

const LIBRARY: &str = "pub fn greeting() -> str:\n  \"hi\"\n";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-migrate")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A project in `directory`: it holds `.git`, so that lsc2 does not look
/// for a record above it, and `files`.
fn project(directory: &Path, files: &[(&str, String)]) {
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    for (file, text) in files {
        let path = directory.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// What a command printed, as its bytes, and its exit status. A whole
/// output compares by its bytes; `out` and `err` give it as text for the
/// partial checks, and fail where it is not UTF-8 rather than decode it
/// lossily, so a stray byte can't pass for U+FFFD.
struct Printed {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Printed {
    fn out(&self) -> &str {
        std::str::from_utf8(&self.stdout).unwrap_or_else(|e| panic!("stdout is not UTF-8 ({e}): {self:?}"))
    }

    fn err(&self) -> &str {
        std::str::from_utf8(&self.stderr).unwrap_or_else(|e| panic!("stderr is not UTF-8 ({e}): {self:?}"))
    }
}

impl std::fmt::Debug for Printed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Printed")
            .field("status", &self.status)
            .field("stdout", &String::from_utf8_lossy(&self.stdout))
            .field("stderr", &String::from_utf8_lossy(&self.stderr))
            .finish()
    }
}

fn printed(program: &Path, directory: &Path, args: &[&str]) -> Printed {
    let output = Command::new(program)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(args)
        .checked_output();
    Printed { status: output.status.code(), stdout: output.stdout, stderr: output.stderr }
}

/// Each file under `directory` but `.git`, by its path under it, with its
/// bytes.
fn files(directory: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, directory: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, found);
            } else {
                found.insert(name, std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(directory, directory, &mut found);
    found
}

/// `--list --json` prints docs/upgrading/rules.json byte for byte, which
/// holds lsc2's table (compiler/lsc2/migrate_table.lsc) to lsc's; each run of `--list` then says on standard error that this lsc
/// makes none of the rules.
#[test]
fn lsc2_lists_lscs_rules_and_says_it_makes_none() {
    let directory = scratch("list");
    project(&directory, &[]);
    let rules = std::fs::read(root().join("docs/upgrading/rules.json")).unwrap();
    for args in [
        &["migrate", "--list"][..],
        &["migrate", "--list", "--json"],
        &["migrate", "--json", "--list", "x.lsc"],
    ] {
        let got = printed(lsc2(), &directory, args);
        assert_eq!(
            (got.status, got.stderr.as_slice()),
            (Some(0), LIST_NOTE.as_bytes()),
            "lsc2 {}: {got:?}",
            args.join(" ")
        );
        if args.contains(&"--json") {
            assert!(got.stdout == rules, "lsc2's table is not docs/upgrading/rules.json byte for byte");
        }
    }
}

/// lsc2's run: its stdout, stderr and status, and the project's files
/// before and after, which must be the same.
fn run_unchanged(directory: &Path, args: &[&str]) -> Printed {
    let before = files(directory);
    let got = printed(lsc2(), directory, args);
    assert_eq!(before, files(directory), "`lsc2 {}` changed files: {got:?}", args.join(" "));
    got
}

/// Where a migration is due, lsc2 makes none: it refuses before it reads a
/// source or writes a file, names the migrations and the step that makes
/// them, with lsc's last Rust release by its tag, lsc-89a37e35, and exits 1.
#[test]
fn lsc2_refuses_a_migration_that_is_due() {
    let directory = scratch("refusals");
    project(&directory, &[("main.lsc", MAIN.into()), ("broken.lsc", "fn main(:\n".into())]);
    let step = "run `lsc migrate` with lsc's last Rust release, lsc-89a37e35, first";
    let all = "new-methods-plain-call, import-unalias, json-error-path, negative-from, task-groups, loops-go-on, must-handle-drops, builtin-methods-win, log-random-waits, io-error-names, port-prints, ui-open-each-render, openapi-components, f-string-braces";
    let got = run_unchanged(&directory, &["migrate"]);
    assert_eq!(
        (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
        (
            Some(1),
            &b""[..],
            format!("error: lsc migrate: no {RECORD} in . or above it, and no --from: code older than this lsc may need 14 migrations that it no longer makes ({all}). For such code, {step}; for code written for this lsc, run `lsc migrate --record` once; changed nothing\n").as_bytes()
        )
    );
    // Named sources are refused alike, before they are read.
    let got = run_unchanged(&directory, &["migrate", "--check", "broken.lsc"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().starts_with("error: lsc migrate: no lightscript.migrated in . or above it"), "{got:?}");
    // And with --bubble-errors, which lsc2 takes but does not use yet.
    let got = run_unchanged(&directory, &["migrate", "--bubble-errors", "--check", "main.lsc"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().starts_with("error: lsc migrate: no lightscript.migrated in . or above it"), "{got:?}");
    // With --from: the migrations released after it, and those not yet
    // released (negative-from, stamped with its merge on Nov 5, is not
    // due for code from Nov 6).
    let got = run_unchanged(&directory, &["migrate", "--from", "2026-11-06", "main.lsc"]);
    assert_eq!(
        (got.status, got.stderr.as_slice()),
        (
            Some(1),
            format!("error: lsc migrate: code from 2026-11-06 needs 10 migrations that this lsc no longer makes (task-groups, loops-go-on, must-handle-drops, builtin-methods-win, log-random-waits, io-error-names, port-prints, ui-open-each-render, openapi-components, f-string-braces): {step}, then this lsc again; changed nothing\n").as_bytes()
        )
    );
    let got = run_unchanged(&directory, &["migrate", "--from", "lsc-0672d078"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(
        got.err().starts_with(&format!(
            "error: lsc migrate: code from lsc-0672d078 needs 14 migrations that this lsc no longer makes ({all})"
        )),
        "{got:?}"
    );
    // A record that does not list them, with or without --from: the
    // record counts with --from, as lsc's does.
    std::fs::write(
        directory.join(RECORD),
        "lsc = \"lsc-47decb3c\"\ndone = [\n  \"new-methods-plain-call\",\n  \"negative-from\",\n]\n",
    )
    .unwrap();
    let got = run_unchanged(&directory, &["migrate", "--json"]);
    assert_eq!(
        (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
        (
            Some(1),
            &b""[..],
            format!("error: lsc migrate: {RECORD} (lsc-47decb3c) does not list 12 migrations that this lsc no longer makes (import-unalias, json-error-path, task-groups, loops-go-on, must-handle-drops, builtin-methods-win, log-random-waits, io-error-names, port-prints, ui-open-each-render, openapi-components, f-string-braces): {step}, then this lsc again; changed nothing\n").as_bytes()
        )
    );
    let got = run_unchanged(&directory, &["migrate", "--from", "2026-11-06"]);
    assert_eq!(
        (got.status, got.stderr.as_slice()),
        (Some(1), format!("error: lsc migrate: code from 2026-11-06 needs 10 migrations that this lsc no longer makes (task-groups, loops-go-on, must-handle-drops, builtin-methods-win, log-random-waits, io-error-names, port-prints, ui-open-each-render, openapi-components, f-string-braces): {step}, then this lsc again; changed nothing\n").as_bytes())
    );
    // --wait-on-error is due where the record does not list it.
    std::fs::write(directory.join(RECORD), "lsc = \"lsc-47decb3c\"\ndone = [\n  \"new-methods-plain-call\",\n  \"import-unalias\",\n  \"json-error-path\",\n  \"negative-from\",\n  \"task-groups\",\n  \"loops-go-on\",\n  \"must-handle-drops\",\n  \"builtin-methods-win\",\n  \"log-random-waits\",\n  \"io-error-names\",\n  \"port-prints\",\n  \"ui-open-each-render\",\n  \"openapi-components\",\n  \"f-string-braces\",\n]\n").unwrap();
    let got = run_unchanged(&directory, &["migrate", "--wait-on-error", "main.lsc"]);
    assert_eq!(
        (got.status, got.stderr.as_slice()),
        (Some(1), format!("error: lsc migrate: {RECORD} (lsc-47decb3c) does not list 1 migration that this lsc no longer makes (wait-on-error): {step}, then this lsc again; changed nothing\n").as_bytes())
    );
    // With every migration listed, the run passes and records.
    let got = printed(lsc2(), &directory, &["migrate", "main.lsc"]);
    assert_eq!(got.status, Some(0), "{got:?}");
}

/// A project recorded by lsc2 `--record`, with `files`.
fn recorded_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = scratch(name);
    let files: Vec<(&str, String)> = files.iter().map(|(file, text)| (*file, text.to_string())).collect();
    project(&directory, &files);
    let got = printed(lsc2(), &directory, &["migrate", "--record"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    directory
}

/// A lone file's snake_case function, which lsc's engine renames and lsc2's
/// check only warns of: lsc2 fails the set, with `--check` too, and records
/// nothing.
#[test]
fn lsc2_fails_a_set_whose_functions_lsc_would_rename() {
    let snake = "fn add_one(n: int in 0..10) -> int in 1..11:\n  n + 1\n\nfn main[log]():\n  _ <= log.out(add_one(1))\n";
    let directory = recorded_project("snake-case", &[("main.lsc", snake)]);
    let reason = "lsc migrate renames snake_case functions, and this lsc does not yet: rename it as the warning says, or run `lsc migrate` with lsc's last Rust release, lsc-89a37e35";
    for (args, tail) in [
        (&["migrate"][..], "recorded nothing: 1 source sets did not migrate"),
        (&["migrate", "--check"], "recorded nothing (--check)"),
    ] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(
            got.err().starts_with("main.lsc:1:1: warning: function names are camelCase: write `addOne`\n"),
            "{got:?}"
        );
        assert!(
            got.err().contains(&format!("lsc migrate: would change 0 files; {tail}\n"))
                || got.err().contains(&format!("lsc migrate: changed 0 files; {tail}\n")),
            "{got:?}"
        );
        assert!(
            got.err().contains(&format!("lsc migrate: `main.lsc` did not migrate: {reason}\n")),
            "{got:?}"
        );
    }
}

/// A package with a module that no root reaches: lsc's engine checks it,
/// and lsc2 does not yet, so it stands aside at the set, exits 2 and
/// records nothing.
#[test]
fn lsc2_stands_aside_at_a_module_no_root_reaches() {
    let unreached = recorded_project(
        "unreached",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/gen/gen.lsc", "pub fn generated() -> int:\n  1\n"),
        ],
    );
    let aside = "lib: stands aside: `lib/gen`, a module of the package that no root reaches, which `lsc migrate` does not check yet\n";
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "lib"]] {
        let got = run_unchanged(&unreached, args);
        assert_eq!(got.status, Some(2), "{got:?}");
        assert!(got.out().starts_with(aside), "{got:?}");
        assert!(got.err().contains("lsc migrate: `lib` did not migrate: lsc2 stands aside\n"), "{got:?}");
    }
}

/// A package with a test file: lsc's engine checks it with the package,
/// and so does lsc2, as `lsc test` builds the package. That build holds the package's own functions to its
/// package.lsc, and not the runner lsc writes, whose `log` the package
/// does not declare (packages.lsc, `checkDeclared`). A test file with an
/// error fails the set, names the error and changes nothing.
#[test]
fn lsc2_checks_a_packages_test_files() {
    let package = recorded_project(
        "package-tests",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/lib.test.lsc", "describe \"lib\":\n  it \"greets\":\n    pass\n"),
        ],
    );
    for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
        let got = run_unchanged(&package, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    std::fs::write(package.join("lib/lib.test.lsc"), BROKEN_TEST).unwrap();
    for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
        let got = run_unchanged(&package, args);
        assert_eq!(got.status, Some(1), "lsc2 {}: {got:?}", args.join(" "));
        assert!(got.err().contains("lsc migrate: `lib` did not migrate: lib/lib.test.lsc:3:"), "{got:?}");
    }
}

/// A test file that names a dependency only the tests use: `tool`'s tests
/// import `util`, which its deps.lsc lists and its own code never names.
const TOOL_TEST: &str = "import util\nimport lsc/testing.{expectEqual}\n\ndescribe \"tool\":\n  it \"greets twice\":\n    expectEqual(util.twice(greeting()), \"hihi\")!\n";

/// A test file whose third line does not check.
const BROKEN_TEST: &str = "describe \"tool\":\n  it \"greets\":\n    n = 1 + \"a\"\n";

/// A folder with test files, `x.test.lsc`, that is no package: lsc's
/// engine checks them with the folder (src/main.rs ran `migrate` inside
/// `with_test_files`), and so does lsc2, with what they import, as `lsc
/// test` builds the folder. A program folder
/// whose tests check migrates; a test file with an error fails its set,
/// names the error and changes nothing.
#[test]
fn lsc2_checks_a_folders_test_files() {
    // A program folder, as a browser-health tool's:
    // its main, a module file, a test file and a deps.lsc that only the
    // test's import needs.
    let program = recorded_project(
        "program-tests",
        &[
            ("tool/main.lsc", "fn main[log]():\n  _ <= log.out(greeting())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", TOOL_TEST),
            ("tool/deps.lsc", "[Dep(name: \"util\", path: \"../util\")]\n"),
            ("util/util.lsc", "pub fn twice(s: str) -> str:\n  s + s\n"),
        ],
    );
    for args in [&["migrate", "--check", "tool"][..], &["migrate", "tool"]] {
        let got = run_unchanged(&program, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    // The same folder, where the test's import names no module: lsc2 read
    // the test file, so the set fails.
    std::fs::remove_file(program.join("tool/deps.lsc")).unwrap();
    let got = run_unchanged(&program, &["migrate", "tool"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(
        got.err().contains("tool/greeting.test.lsc:1:1: error: `import util` names no module"),
        "{got:?}"
    );
    assert!(
        got.err().contains("lsc migrate: `tool` did not migrate: tool/greeting.test.lsc:1:1: "),
        "{got:?}"
    );
    // A test file with a type error fails the folder's set, which records
    // nothing.
    let broken = recorded_project(
        "test-files-broken",
        &[
            ("tool/main.lsc", "fn main[log]():\n  _ <= log.out(greeting())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", BROKEN_TEST),
        ],
    );
    let got = run_unchanged(&broken, &["migrate", "tool"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("tool/greeting.test.lsc:3:"), "{got:?}");
    assert!(got.err().contains("lsc migrate: `tool` did not migrate: tool/greeting.test.lsc:3:"), "{got:?}");
}

/// A `#!` line with a size in the old spelling, in a file that only a
/// test file imports: lsc's engine reads that file with the folder's
/// tests (`with_test_files`), and so does lsc2's test build, where a `#!`
/// line is allowed only on the program's first line. So the set fails,
/// names the file and records nothing. Without the test file, nothing
/// reads the file and the set migrates.
#[test]
fn lsc2_fails_a_set_whose_test_files_import_an_old_header() {
    let header = recorded_project(
        "test-import-header",
        &[
            ("tool/main.lsc", "fn main[log]():\n  _ <= log.out(greeting())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", TOOL_TEST),
            ("tool/deps.lsc", "[Dep(name: \"util\", path: \"../util\")]\n"),
            (
                "util/util.lsc",
                "#!/usr/bin/env -S lsc run --memory 64mb\npub fn twice(s: str) -> str:\n  s + s\n",
            ),
        ],
    );
    for args in [&["migrate", "--check", "tool"][..], &["migrate", "tool"]] {
        let got = run_unchanged(&header, args);
        assert_eq!(got.status, Some(1), "lsc2 {}: {got:?}", args.join(" "));
        assert!(got.err().contains("util/util.lsc:1:"), "{got:?}");
        assert!(got.err().contains("lsc migrate: `tool` did not migrate: "), "{got:?}");
    }
    std::fs::remove_file(header.join("tool/greeting.test.lsc")).unwrap();
    let got = run_unchanged(&header, &["migrate", "tool"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(!got.err().contains("did not migrate"), "{got:?}");
}

/// A library folder: no `main` and no package.lsc, with a test file, as a
/// --fix-file line names one (`--dep json=libs/json libs/util`).
const TEXT_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"same\":\n  it \"gives back its text\":\n    expectEqual(same(\"a\"), \"a\")!\n";

/// A test file that reads a function of another source in the set.
const MIXED_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"tool\":\n  it \"greets loudly\":\n    expectEqual(greeting() + extra(), \"hi!\")!\n";

/// The two other paths a folder with test files reaches: a library folder
/// with no `main`, checked through `checkedAt` with `main` optional and
/// the folder's test build; and a set of several sources, one of them
/// such a folder, checked through `checkedSources` with the test build.
/// Each migrates when its test files check, and fails, naming the test
/// file's error and changing nothing, when one does not.
#[test]
fn lsc2_checks_test_files_of_a_library_and_of_several_sources() {
    let library = recorded_project(
        "library-tests",
        &[("libs/text/t.lsc", "pub fn same(s: str) -> str:\n  s\n"), ("libs/text/t.test.lsc", TEXT_TEST)],
    );
    for args in [&["migrate", "--check", "libs/text"][..], &["migrate", "libs/text"]] {
        let got = run_unchanged(&library, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    std::fs::write(library.join("libs/text/t.test.lsc"), BROKEN_TEST).unwrap();
    let got = run_unchanged(&library, &["migrate", "libs/text"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(
        got.err().contains("lsc migrate: `libs/text` did not migrate: libs/text/t.test.lsc:3:"),
        "{got:?}"
    );

    let several = recorded_project(
        "several-sources-tests",
        &[
            ("tool/main.lsc", "fn main[log]():\n  _ <= log.out(greeting() + extra())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", MIXED_TEST),
            ("more/extra.lsc", "pub fn extra() -> str:\n  \"!\"\n"),
        ],
    );
    for args in
        [&["migrate", "--check", "tool", "more/extra.lsc"][..], &["migrate", "tool", "more/extra.lsc"]]
    {
        let got = run_unchanged(&several, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    std::fs::write(several.join("tool/greeting.test.lsc"), BROKEN_TEST).unwrap();
    let got = run_unchanged(&several, &["migrate", "tool", "more/extra.lsc"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("tool/greeting.test.lsc:3:"), "{got:?}");
    assert!(got.err().contains("lsc migrate: `tool more/extra.lsc` did not migrate: "), "{got:?}");
}

/// A set of several sources, one a folder with test files and one a
/// package folder with a test file of its own: the set's test build reads
/// both folders' files and test files as one program, whose root is the
/// folder that holds them both, and reads no package.lsc as a manifest,
/// so the set migrates. A package test file with an error fails it.
#[test]
fn lsc2_checks_a_set_of_a_folder_and_a_package_with_test_files() {
    let mixed = recorded_project(
        "mixed-package-tests",
        &[
            ("tool/main.lsc", "fn main[log]():\n  _ <= log.out(greeting() + extra())\n"),
            ("tool/extra.lsc", "pub fn extra() -> str:\n  \"!\"\n"),
            ("tool/extra.test.lsc", MIXED_TEST),
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/lib.test.lsc", "describe \"lib\":\n  it \"greets\":\n    pass\n"),
        ],
    );
    for args in [&["migrate", "--check", "tool", "lib"][..], &["migrate", "tool", "lib"]] {
        let got = run_unchanged(&mixed, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    std::fs::write(mixed.join("lib/lib.test.lsc"), BROKEN_TEST).unwrap();
    let got = run_unchanged(&mixed, &["migrate", "tool", "lib"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("lsc migrate: `tool lib` did not migrate: lib/lib.test.lsc:3:"), "{got:?}");
}

/// An error lsc's engine does not repair: lsc2 prints its check's first
/// error, then lsc's line for a set that did not migrate, and records
/// nothing.
#[test]
fn lsc2_records_nothing_where_a_set_does_not_check() {
    let broken = "fn main[log]():\n  _ <= log.out(1 + \"a\")\n";
    let directory = recorded_project("broken", &[("main.lsc", broken)]);
    let got = run_unchanged(&directory, &["migrate"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().starts_with("main.lsc:2:"), "{got:?}");
    assert!(
        got.err().contains("lsc migrate: changed 0 files; recorded nothing: 1 source sets did not migrate\n"),
        "{got:?}"
    );
    assert!(got.err().contains("lsc migrate: `main.lsc` did not migrate: main.lsc:2:"), "{got:?}");
    assert!(got.err().ends_with("lsc migrate: once they are fixed, run `lsc migrate` again\n"), "{got:?}");
}

/// In a program of modules, lsc's engine only warns of a snake_case
/// function and renames nothing, so lsc2 passes too, with `lsc check`'s
/// warning, and records the project.
#[test]
fn lsc2_passes_a_program_of_modules_with_a_snake_case_function() {
    let main = "import util\n\nfn add_one(n: int in 0..10) -> int in 1..11:\n  n + 1\n\nfn main[log]():\n  _ <= log.out(util.twice(add_one(1)))\n";
    let util = "pub fn twice(n: int in 0..20) -> int in 0..40:\n  n * 2\n";
    let directory = scratch("modules-snake-lsc2");
    project(&directory, &[("main.lsc", main.into()), ("util/util.lsc", util.into())]);
    assert_eq!(printed(lsc2(), &directory, &["migrate", "--record"]).status, Some(0));
    let got = printed(lsc2(), &directory, &["migrate"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(got.err().contains("warning: "), "{got:?}");
    assert!(got.err().contains("recorded lsc "), "{got:?}");
}

/// A script whose `#!` line spells a size the old way, which lsc's engine
/// respells and no check reads: lsc2 fails the set, with `--check` too,
/// and records nothing.
#[test]
fn lsc2_fails_a_script_whose_header_lsc_would_respell() {
    let script = "#!/usr/bin/env -S lsc run --memory 64mb\nfn main[log]():\n  _ <= log.out(\"hi\")\n";
    let directory = recorded_project("old-header", &[("tool.lsc", script)]);
    let reason = "tool.lsc: its `#!` line spells a size `64mb`, which lsc migrate respells `64_mib` and this lsc does not yet: write `64_mib`, or run `lsc migrate` with lsc's last Rust release, lsc-89a37e35";
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "tool.lsc"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(
            got.err().contains(&format!("lsc migrate: `tool.lsc` did not migrate: {reason}\n")),
            "{got:?}"
        );
    }
    // A `#!` line that ends the file with a carriage return and no line
    // feed: lsc strips the `\r` (the fifth review's case).
    let directory = recorded_project(
        "old-header-cr",
        &[("a.lsc", "#!/usr/bin/env -S lsc run --memory 64mb\r"), ("b.lsc", MAIN)],
    );
    let got = run_unchanged(&directory, &["migrate", "--check", "a.lsc", "b.lsc"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("did not migrate: a.lsc: its `#!` line spells a size `64mb`"), "{got:?}");
}

/// A file with no import that lsc2 links on its own, as one that calls
/// `callerLocation()`: lsc reads it alone and renames its snake_case
/// function, so lsc2 fails it as it fails any lone file.
#[test]
fn lsc2_fails_a_lone_file_that_it_links_itself() {
    let snake =
        "fn where_am_i() -> str:\n  callerLocation()\n\nfn main[log]():\n  _ <= log.out(where_am_i())\n";
    let directory = recorded_project("lone-linked", &[("main.lsc", snake)]);
    for args in [&["migrate"][..], &["migrate", "--check"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("did not migrate: lsc migrate renames snake_case functions"), "{got:?}");
    }
}

/// A name that is not UTF-8, which lsc2's project walks give with U+FFFD
/// (compiler/lsc2/modules.lsc, `projectNames` and `unclearName`): lsc walks such a folder and
/// reads such a file by its bytes, and lsc2 would find another entry or
/// none, then record a project with a program it skipped. It stands aside
/// at the entry instead, with `--check` and `--json` too, exits 2 and
/// records nothing. Named sources go to lsc2's
/// check, which stands aside at such a `.lsc` file in a module, so a
/// package's module that holds only one is a module no root reaches.
#[cfg(unix)]
#[test]
fn lsc2_stands_aside_at_a_name_that_is_not_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let aside = "stands aside: a file name with U+FFFD, which may stand for bytes that are not UTF-8\n";
    let folder = recorded_project("unclear-folder", &[("main.lsc", MAIN)]);
    let unclear = folder.join(OsStr::from_bytes(b"app\xff"));
    std::fs::create_dir_all(&unclear).unwrap();
    std::fs::write(unclear.join("main.lsc"), MAIN).unwrap();
    let file = recorded_project("unclear-file", &[("main.lsc", MAIN)]);
    std::fs::write(file.join(OsStr::from_bytes(b"tool\xff.lsc")), MAIN).unwrap();
    for (directory, entry) in [(&folder, "app\u{FFFD}"), (&file, "tool\u{FFFD}.lsc")] {
        for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "--json"]] {
            let got = run_unchanged(directory, args);
            assert_eq!(got.status, Some(2), "{got:?}");
            assert!(got.out().starts_with(&format!("{entry}: {aside}")), "{got:?}");
            if !args.contains(&"--json") {
                assert!(
                    got.err()
                        .contains(&format!("lsc migrate: `{entry}` did not migrate: lsc2 stands aside\n")),
                    "{got:?}"
                );
            }
        }
    }
    let module =
        recorded_project("unclear-module", &[("lib/package.lsc", PACKAGE), ("lib/lib.lsc", LIBRARY)]);
    std::fs::create_dir_all(module.join("lib/gen")).unwrap();
    std::fs::write(module.join("lib/gen").join(OsStr::from_bytes(b"gen\xff.lsc")), LIBRARY).unwrap();
    let got = run_unchanged(&module, &["migrate", "--check", "lib"]);
    assert_eq!(got.status, Some(2), "{got:?}");
    assert!(
        got.out().starts_with("lib: stands aside: `lib/gen`, a module of the package that no root reaches, which `lsc migrate` does not check yet\n"),
        "{got:?}"
    );
}

/// A record that is not UTF-8 stops lsc2 with lsc's message, before it
/// writes anything.
#[test]
fn lsc2_says_what_lsc_says_of_a_record_that_is_not_utf8() {
    let directory = scratch("record-not-utf8");
    project(&directory, &[("main.lsc", MAIN.into())]);
    std::fs::write(directory.join(RECORD), b"lsc = \"lsc-\xff\"\ndone = [\n]\n").unwrap();
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "--json"]] {
        let got = run_unchanged(&directory, args);
        assert!(got.err().contains("stream did not contain valid UTF-8"), "{got:?}");
    }
}

/// The table's text, and each of its record lines read as `migrateTable`'s
/// strings are: the line as written and its six tab-separated fields, with
/// the string's escapes read as lsc reads them. A line that is not a quoted
/// record fails here, so no check reads a line differently from another.
fn table_records() -> (String, Vec<(String, Vec<String>)>) {
    let text = std::fs::read_to_string(root().join("compiler/lsc2/migrate_table.lsc")).unwrap();
    let list = text.split_once("fn migrateTable() -> List<str>:\n  [\n").expect("migrateTable's list").1;
    let list = list.split_once("\n  ]\n").expect("the list's `]`").0;
    let mut records = Vec::new();
    for line in list.lines() {
        let source = line
            .strip_prefix("    \"")
            .and_then(|l| l.strip_suffix('"'))
            .unwrap_or_else(|| panic!("not a record line: {line:?}"));
        // The string's own text, its escapes read, as lsc splits it.
        let record =
            source.replace("\\\\", "\u{1}").replace("\\t", "\t").replace("\\\"", "\"").replace('\u{1}', "\\");
        let fields: Vec<String> = record.split('\t').map(str::to_string).collect();
        assert_eq!(fields.len(), 6, "six fields: {line:?}");
        records.push((line.to_string(), fields));
    }
    (text, records)
}

/// compiler/lsc2/migrate_table.lsc, which `merge=union` merges: every line of its list is one whole rule (six
/// tab-separated fields, a known kind, opt-in `true` or `false`, an id and
/// a summary), no id appears twice, and no retired id (`migrateRetired`)
/// is back, so a line a union kept twice or brought back, or a rule
/// written in another form, fails here and is never left out silently.
#[test]
fn the_rule_table_is_one_whole_rule_a_line_with_no_id_twice() {
    let (text, records) = table_records();
    let retired_list = text.split_once("fn migrateRetired() -> List<str>:\n").expect("migrateRetired").1;
    // `[]`, or `[` and `]` with one quoted id on each line between: any
    // other form would let the check read no ids and pass.
    let body: Vec<&str> = retired_list.lines().take_while(|l| l.starts_with("  ")).collect();
    let retired: Vec<String> = if body == ["  []"] {
        Vec::new()
    } else {
        assert!(
            body.len() >= 2 && body[0] == "  [" && body[body.len() - 1] == "  ]",
            "migrateRetired is `[]` or one id a line: {body:?}"
        );
        body[1..body.len() - 1]
            .iter()
            .map(|l| {
                l.strip_prefix("    \"")
                    .and_then(|l| l.strip_suffix('"'))
                    .unwrap_or_else(|| panic!("migrateRetired: not one quoted id: {l:?}"))
                    .to_string()
            })
            .collect()
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0;
    for (line, fields) in &records {
        assert_eq!(fields.len(), 6, "six fields: {line:?}");
        assert!(!fields[0].is_empty() && !fields[5].is_empty(), "an id and a summary: {line:?}");
        assert!(["fix", "migration", "note"].contains(&fields[1].as_str()), "a known kind: {line:?}");
        assert!(["true", "false"].contains(&fields[4].as_str()), "opt-in true or false: {line:?}");
        assert!(seen.insert(fields[0].clone()), "the id {} twice", fields[0]);
        assert!(!retired.contains(&fields[0]), "the retired id {} is back in the table", fields[0]);
        count += 1;
    }
    let json = std::fs::read_to_string(root().join("docs/upgrading/rules.json")).unwrap();
    assert_eq!(json.matches("{\"id\": ").count(), count, "the table's rules and rules.json's");
}

/// The ids of every migration and note the table held when this check was
/// added. The list grows only in a PR that makes lsc2 make a new migration or
/// note and `migrateAfter` make it due.
const FROZEN_MIGRATION_IDS: [&str; 15] = [
    "new-methods-plain-call",
    "wait-on-error",
    "import-unalias",
    "json-error-path",
    "negative-from",
    "task-groups",
    "loops-go-on",
    "must-handle-drops",
    "builtin-methods-win",
    "log-random-waits",
    "io-error-names",
    "port-prints",
    "ui-open-each-render",
    "openapi-components",
    "f-string-braces",
];

/// `migrateAfter` (migrate.lsc) makes a migration or note due only by its
/// time, and a project with a record whose pin is from lsc's last Rust
/// release on has every one done whatever its time. lsc2 makes no migration
/// itself. So a new migration or note is skipped and recorded as done, or
/// refused with no release that makes it, until lsc2 makes it and
/// `migrateAfter` makes it due: no stamp does that. A new id fails here until
/// then.
#[test]
fn no_migration_or_note_is_added_before_migrate_after_can_make_it_due() {
    let (_, records) = table_records();
    let new: Vec<&str> = records
        .iter()
        .filter(|(_, f)| f[1] == "migration" || f[1] == "note")
        .map(|(_, f)| f[0].as_str())
        .filter(|id| !FROZEN_MIGRATION_IDS.contains(id))
        .collect();
    assert!(
        new.is_empty(),
        "the migration or note {new:?} is new: lsc2 makes no migration or note, and `migrateAfter` \
         (compiler/lsc2/migrate.lsc) marks it done for code pinned from lsc's last Rust release on; first make \
         lsc2 make it and `migrateAfter` make it due, then add its id to FROZEN_MIGRATION_IDS in that same PR"
    );
}

/// Each rule id that compiler/lsc2 fires or looks up by name has a line
/// in the table: an id a merge lost, or a rule PR forgot, would make `lsc
/// fix` hold that rule as an unknown migration with no test going red.
#[test]
fn every_rule_the_compiler_names_is_in_the_table() {
    let table = std::fs::read_to_string(root().join("compiler/lsc2/migrate_table.lsc")).unwrap();
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(root().join("compiler/lsc2")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("lsc") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for opener in ["rules.fire(\"", "migrateRule(\""] {
            for (at, _) in text.match_indices(opener) {
                let rest = &text[at + opener.len()..];
                let end = rest.find('"').unwrap();
                let id = &rest[..end];
                // A name built from pieces, as `"retired-" + name`, is no
                // whole id.
                if rest[end + 1..].trim_start().starts_with('+') {
                    continue;
                }
                if !table.contains(&format!("    \"{id}\\t")) {
                    missing.push(format!("{}: {id}", path.display()));
                }
            }
        }
    }
    assert!(missing.is_empty(), "rules the compiler names with no line in migrate_table.lsc: {missing:?}");
}

/// The commit of lsc-2ba86be0, a release after lsc's last Rust release.
const PIN_COMMIT: &str = "2ba86be093f31d3fc57ff422c3064c7224b54f11";

/// What a project that builds on a release after lsc's last Rust release
/// holds: a pin, and `str` in its sources, as code written since the flag
/// day has it.
fn pinned_project(name: &str, commit: &str) -> PathBuf {
    let directory = scratch(name);
    project(
        &directory,
        &[
            ("main.lsc", "fn greet(who: str) -> str:\n  \"hi \" + who\n\nfn main[log]():\n  _ <= log.out(greet(\"a\"))\n".into()),
            ("lightscript.pin", format!("commit = \"{commit}\"\nlsc_sha256 = \"commit-only\"\n")),
        ],
    );
    directory
}

/// With no record, the project's pin says which release its code is
/// from: a repo that builds on a release after lsc's last Rust release
/// has made every migration, so `--check` is clean, and a bump writes the
/// record, with no `--record` by hand.
#[test]
fn lsc2_takes_the_pin_for_the_release_the_code_is_from() {
    let directory = pinned_project("pin-clean", PIN_COMMIT);
    let got = run_unchanged(&directory, &["migrate", "--check"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(got.out().contains("lsc migrate: from lsc-2ba86be0 (lightscript.pin), to "), "{got:?}");
    assert!(got.err().contains("recorded nothing (--check)"), "{got:?}");
    let got = printed(lsc2(), &directory, &["migrate"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    let record = std::fs::read_to_string(directory.join(RECORD)).expect("the bump writes the record");
    assert!(record.contains("\"f-string-braces\""), "{record}");
    // The record counts from then on, pin or no.
    std::fs::remove_file(directory.join("lightscript.pin")).unwrap();
    let got = run_unchanged(&directory, &["migrate", "--check"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    // A pin that names no release lsc knows is no evidence, and the refusal
    // stands: a build no release names, a commit older than the releases it
    // lists, one it has not heard of.
    for (name, commit) in [
        ("pin-none", "commit-only"),
        ("pin-old-commit", "1234567800000000000000000000000000000000"),
        ("pin-unlisted", "abcdef0100000000000000000000000000000000"),
    ] {
        let unknown = pinned_project(name, commit);
        let got = run_unchanged(&unknown, &["migrate", "--check"]);
        assert_eq!(got.status, Some(1), "{commit}: {got:?}");
        if commit == "commit-only" {
            assert!(
                got.err().contains("no lightscript.migrated in . or above it, and no --from"),
                "{commit}: {got:?}"
            );
            assert!(got.err().contains("may need 14 migrations"), "{commit}: {got:?}");
        } else {
            let short = &commit[..8];
            assert!(
                got.err().contains(&format!("and its lightscript.pin names lsc-{short}, which this lsc does not know: that release is newer than this lsc, or no release list names it")),
                "{commit}: {got:?}"
            );
            assert!(
                got.err().contains(&format!("run `lsc migrate --from lsc-{short}`; if it is older, run `lsc migrate` with lsc's last Rust release")),
                "{commit}: {got:?}"
            );
        }
    }
}

/// A record that lacks a migration, beside a pin: a pin at a release from
/// lsc's last Rust release on has it done, and an older one does not.
#[test]
fn lsc2_lets_a_recent_pin_cover_what_a_record_lacks() {
    let record = "lsc = \"lsc-47decb3c\"\ndone = [\n  \"new-methods-plain-call\",\n  \"import-unalias\",\n  \"json-error-path\",\n  \"negative-from\",\n  \"task-groups\",\n  \"loops-go-on\",\n  \"must-handle-drops\",\n  \"builtin-methods-win\",\n  \"log-random-waits\",\n  \"io-error-names\",\n  \"port-prints\",\n  \"ui-open-each-render\",\n  \"openapi-components\",\n]\n";
    let recent = pinned_project("record-recent-pin", PIN_COMMIT);
    std::fs::write(recent.join(RECORD), record).unwrap();
    let got = run_unchanged(&recent, &["migrate", "--check"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    let old = pinned_project("record-old-pin", "ff87681500000000000000000000000000000000");
    std::fs::write(old.join(RECORD), record).unwrap();
    let got = run_unchanged(&old, &["migrate", "--check"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(
        got.err().contains("does not list 1 migration that this lsc no longer makes (f-string-braces)"),
        "{got:?}"
    );
    // No pin, as before: the record alone decides.
    let none = recorded_project("record-no-pin", &[("main.lsc", MAIN)]);
    std::fs::write(none.join(RECORD), record).unwrap();
    let got = run_unchanged(&none, &["migrate", "--check"]);
    assert_eq!(got.status, Some(1), "{got:?}");
}

/// A pin older than the migrations names them, and the hop it suggests is
/// through lsc's last Rust release, never back before the pin; a pin at
/// or after that release gets no hop.
#[test]
fn lsc2_suggests_no_hop_back_past_the_pin() {
    let step = "run `lsc migrate` with lsc's last Rust release, lsc-89a37e35, first";
    let old = pinned_project("pin-old", "ff87681500000000000000000000000000000000");
    let got = run_unchanged(&old, &["migrate", "--check"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(
        got.err().starts_with("error: lsc migrate: no lightscript.migrated in . or above it, and its lightscript.pin names lsc-ff876815, which is older than"),
        "{got:?}"
    );
    assert!(got.err().contains(step), "{got:?}");
    // Past the last Rust release, a migration still due (the opt-in one)
    // has no earlier release to be made by.
    let new = pinned_project("pin-new", PIN_COMMIT);
    let got = run_unchanged(&new, &["migrate", "--wait-on-error"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("no earlier release can make them"), "{got:?}");
    assert!(!got.err().contains("run `lsc migrate` with"), "{got:?}");
}

/// `--from` takes any release by its tag, as the message of `lsc pin
/// upgrade` and the upgrade notes give it: one after lsc's last Rust
/// release has every migration done, one before it its own time.
#[test]
fn lsc2_from_takes_any_release_by_its_tag() {
    let directory = pinned_project("from-tag", PIN_COMMIT);
    for from in ["lsc-2ba86be0", "2ba86be0", PIN_COMMIT] {
        let got = run_unchanged(&directory, &["migrate", "--check", "--from", from, "main.lsc"]);
        assert_eq!(got.status, Some(0), "--from {from}: {got:?}");
        assert!(got.out().contains(&format!("from {from} (--from)")), "{got:?}");
    }
    let got = run_unchanged(&directory, &["migrate", "--from", "lsc-ff876815", "main.lsc"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("code from lsc-ff876815 needs"), "{got:?}");
}

/// The line `migrate` prints for the set `sources`: "lsc migrate: `<sources>`
/// did not migrate: ...".
fn did_not_migrate(got: &Printed, sources: &str) -> String {
    let start = format!("lsc migrate: `{sources}` did not migrate: ");
    got.err()
        .lines()
        .find(|line| line.starts_with(&start))
        .unwrap_or_else(|| panic!("no line for {sources}: {got:?}"))
        .to_string()
}

/// A set whose first error an `lsc fix` rule repairs says which rule, as
/// pacific-new-york-site's four sources do (a `!` on a sure `json.encode<R>`,
/// a `json.JsonError` test of its value), at its pin lsc-2ba86be0; an error
/// no rule repairs says none.
#[test]
fn lsc2_check_names_the_fix_rule_for_an_error_it_repairs() {
    let head = "import lsc/json\n\nstruct R:\n  x: int\n\n";
    let bang = format!("{head}fn main[log]():\n  r = R(x: 1)\n  x = json.encode<R>(r)!\n  _ <= log.out(x)\n");
    let dead = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError:\n    return\n  _ <= log.out(e)\n"
    );
    let compound = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError or e == \"\":\n    return\n  _ <= log.out(e)\n"
    );
    let with_else = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError:\n    return\n  else:\n    _ <= log.out(e)\n"
    );
    let other = "fn main[log]():\n  x: int = \"a\"\n  _ <= log.out(x)\n";
    let directory = scratch("fix-hint");
    project(
        &directory,
        &[
            ("bang.lsc", bang),
            ("dead.lsc", dead),
            ("compound.lsc", compound),
            ("with_else.lsc", with_else),
            ("other.lsc", other.to_string()),
            ("lightscript.pin", format!("commit = \"{PIN_COMMIT}\"\nlsc_sha256 = \"commit-only\"\n")),
        ],
    );
    let got = run_unchanged(&directory, &["migrate", "--check"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    let line = did_not_migrate(&got, "bang.lsc");
    assert!(line.contains("nothing to bubble"), "{line}");
    assert!(line.ends_with("; run lsc fix (rule needless-bang)"), "{line}");
    let line = did_not_migrate(&got, "dead.lsc");
    assert!(line.contains("this test is never true"), "{line}");
    assert!(line.ends_with("; run lsc fix (rule dead-type-test)"), "{line}");
    // `fxDropDeadTest` makes no edit for these, so `lsc fix` leaves the error.
    for set in ["compound.lsc", "with_else.lsc"] {
        let line = did_not_migrate(&got, set);
        assert!(line.contains("this test is never true"), "{line}");
        assert!(!line.contains("run lsc fix"), "{line}");
    }
    let line = did_not_migrate(&got, "other.lsc");
    assert!(!line.contains("run lsc fix"), "{line}");
}
