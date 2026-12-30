//! `lsc migrate`, stage A (compiler/lsc/
//! migrate.lsc): lsc's command, record and report, with no rule.
//!
//! lsc2's departures from lsc, each checked against lsc2's own
//! text: `--list`'s table and note, the refusal of a migration
//! that is due, and the sets lsc2 fails or stands aside at, where lsc
//! would change or check files that lsc2 does not yet. None of
//! them records the project. A folder's test files, which lsc checks, lsc2
//! checks too, including a package's otherwise-unreached modules. The comparisons with `lsc
//! migrate`, and the checks that read src/migrate.rs, went with the Rust
//! lsc.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

/// The record's file name.
const RECORD: &str = "lightscript.migrated";

/// What lsc prints on standard error after `--list`.
const LIST_NOTE: &str =
    "lsc migrate: this lsc makes none of these rules: lsc's last Rust release, lsc-89a37e35, makes them\n";

const MAIN: &str = "fn main[log]():\n  log(\"hi\")\n";

const PACKAGE: &str = "Package(\n  name: \"me/lib\"\n  version: \"0.1.0\"\n)\n";

const LIBRARY: &str = "pub fn greeting() -> str:\n  \"hi\"\n";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-migrate")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A project in `directory`: it holds `.git`, so that lsc does not look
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
/// holds lsc2's table (compiler/lsc/migrate_table.lsc) to lsc's; each run of `--list` then says on standard
/// error that this lsc makes none of the rules.
#[test]
fn lsc_lists_lscs_rules_and_says_it_makes_none() {
    let directory = scratch("list");
    project(&directory, &[]);
    let rules = std::fs::read(root().join("docs/upgrading/rules.json")).unwrap();
    for args in [
        &["migrate", "--list"][..],
        &["migrate", "--list", "--json"],
        &["migrate", "--json", "--list", "x.lsc"],
    ] {
        let got = printed(lsc_bound(), &directory, args);
        assert_eq!(
            (got.status, got.stderr.as_slice()),
            (Some(0), LIST_NOTE.as_bytes()),
            "lsc {}: {got:?}",
            args.join(" ")
        );
        if args.contains(&"--json") {
            assert!(got.stdout == rules, "lsc's table is not docs/upgrading/rules.json byte for byte");
        }
    }
}

/// lsc's run: its stdout, stderr and status, and the project's files
/// before and after, which must be the same.
fn run_unchanged(directory: &Path, args: &[&str]) -> Printed {
    let before = files(directory);
    let got = printed(lsc_bound(), directory, args);
    assert_eq!(before, files(directory), "`lsc {}` changed files: {got:?}", args.join(" "));
    got
}

/// Where a migration is due, lsc2 makes none: it refuses before it reads a
/// source or writes a file, names the migrations and the step that makes
/// them, with lsc's last Rust release by its tag, lsc-89a37e35, and exits 1.
#[test]
fn lsc_refuses_a_migration_that_is_due() {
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
    // And with --bubble-errors, which lsc takes but does not use yet.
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
    let got = printed(lsc_bound(), &directory, &["migrate", "main.lsc"]);
    assert_eq!(got.status, Some(0), "{got:?}");
}

/// A project recorded by lsc `--record`, with `files`.
fn recorded_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = scratch(name);
    let files: Vec<(&str, String)> = files.iter().map(|(file, text)| (*file, text.to_string())).collect();
    project(&directory, &files);
    let got = printed(lsc_bound(), &directory, &["migrate", "--record"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    directory
}

/// A lone file's snake_case function, which lsc's engine renames and lsc2's
/// check only warns of: lsc2 fails the set, with `--check` too, and records
/// nothing.
#[test]
fn lsc_fails_a_set_whose_functions_lsc_would_rename() {
    let snake =
        "fn add_one(n: int in 0..10) -> int in 1..11:\n  n + 1\n\nfn main[log]():\n  log(add_one(1))\n";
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

/// Departure 4 is closed: each unreached module is checked as a root,
/// including nested folders and their tests, without changing the project.
#[test]
fn lsc_checks_every_module_no_root_reaches() {
    let unreached = recorded_project(
        "unreached",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/gen/gen.lsc", "pub fn generated() -> int:\n  1\n"),
            ("lib/gen/nested/nested.lsc", "pub fn another() -> int:\n  2\n"),
        ],
    );
    for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
        let got = run_unchanged(&unreached, args);
        assert_eq!(got.status, Some(0), "{got:?}");
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    // A good first folder must not hide an error in a later, deeper one.
    std::fs::write(unreached.join("lib/gen/nested/nested.lsc"), "pub fn another() -> int:\n  \"no\"\n")
        .unwrap();
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "lib"]] {
        let got = run_unchanged(&unreached, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(
            got.err().contains("lib/gen/nested/nested.lsc:2:3: error: expected `int`, found `str`"),
            "{got:?}"
        );
        assert!(
            got.err().contains("lsc migrate: `lib` did not migrate: lib/gen/nested/nested.lsc:2:3:"),
            "{got:?}"
        );
        assert!(!got.out().contains("stands aside"), "{got:?}");
    }
}

/// An unreached folder brings its .test.lsc files even when another
/// unreached module imports it first (imports never bring test files).
/// Cover both conventional test/ and tests/, and a test-only nested folder.
#[test]
fn lsc_checks_unreached_nested_test_folders_independently() {
    for folder in ["test", "tests"] {
        let directory = recorded_project(
            &format!("unreached-{folder}"),
            &[
                ("lib/package.lsc", PACKAGE),
                ("lib/lib.lsc", LIBRARY),
                ("lib/alpha/alpha.lsc", "import beta\npub fn first() -> int:\n  beta.second()\n"),
                ("lib/alpha/deps.lsc", "[Dep(name: \"beta\", path: \"../beta\")]\n"),
                ("lib/beta/beta.lsc", "pub fn second() -> int:\n  2\n"),
                ("lib/beta/beta.test.lsc", "describe \"beta\":\n  it \"checks\":\n    pass\n"),
                (
                    &format!("lib/{folder}/nested/check.test.lsc"),
                    "describe \"nested\":\n  it \"checks\":\n    pass\n",
                ),
            ],
        );
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(0), "{got:?}");
            assert!(!got.out().contains("stands aside"), "{got:?}");
        }
        for file in ["lib/beta/beta.test.lsc".to_string(), format!("lib/{folder}/nested/check.test.lsc")] {
            let original = std::fs::read(directory.join(&file)).unwrap();
            std::fs::write(directory.join(&file), "import missing\n").unwrap();
            for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
                let got = run_unchanged(&directory, args);
                assert_eq!(got.status, Some(1), "{got:?}");
                assert!(
                    got.err().contains(&format!("{file}:1:1: error: `import missing` names no module")),
                    "{got:?}"
                );
                assert!(
                    got.err().contains(&format!("lsc migrate: `lib` did not migrate: {file}:1:1:")),
                    "{got:?}"
                );
                assert!(!got.out().contains("stands aside"), "{got:?}");
            }
            std::fs::write(directory.join(&file), original).unwrap();
        }
    }
}

/// A spelling with a trailing slash must not let the member walk pick up
/// a deps.lsc outside its enclosing package. Dot spellings stay bounded too.
#[test]
fn lsc_bounds_package_program_search_for_source_spellings() {
    let directory = recorded_project(
        "program-boundary-spellings",
        &[
            ("deps.lsc", "[]\n"),
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/helpers/helpers.lsc", "pub fn snake_case() -> int:\n  1\n"),
        ],
    );
    let absolute = format!("{}/", directory.join("lib").display());
    for source in ["lib", "lib/", "./lib", "./lib/", absolute.as_str()] {
        let got = run_unchanged(&directory, &["migrate", "--check", source]);
        assert_eq!(got.status, Some(0), "{source}: {got:?}");
        assert!(!got.out().contains("stands aside"), "{source}: {got:?}");
    }
    for source in [".", "./"] {
        let got = run_unchanged(&directory.join("lib"), &["migrate", "--check", source]);
        assert_eq!(got.status, Some(0), "{source}: {got:?}");
        assert!(!got.out().contains("stands aside"), "{source}: {got:?}");
    }
}

/// A deps.lsc gives a test folder its own program scope, even inside a
/// package. In particular, its parent dependency must not resolve to the
/// test program itself through the package's self-name alias.
#[test]
fn lsc_keeps_test_folder_dependencies_separate_from_the_parent_package() {
    for folder in ["test", "tests"] {
        let source = format!("lib/{folder}/check.test.lsc");
        let deps = format!("lib/{folder}/deps.lsc");
        let directory = recorded_project(
            &format!("test-folder-deps-{folder}"),
            &[
                ("lib/package.lsc", PACKAGE),
                ("lib/lib.lsc", LIBRARY),
                (&deps, "[Dep(name: \"lib\", path: \"..\")]\n"),
                (&source, "import lib\ndescribe \"separate\":\n  it \"checks\":\n    n = lib.greeting()\n"),
                ("extra/extra.lsc", "pub fn same(s: str) -> str:\n  s\n"),
            ],
        );
        let got = printed(lsc_bound(), &directory, &["check", "--tests", &format!("lib/{folder}")]);
        assert_eq!(got.status, Some(0), "{got:?}");
        for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(0), "{got:?}");
            assert!(!got.out().contains("stands aside"), "{got:?}");
        }
        // Dependencies absent from the enclosing manifest belong to this
        // program too, even if only its test sources import them.
        std::fs::write(
            directory.join(&deps),
            "[Dep(name: \"lib\", path: \"..\"), Dep(name: \"extra\", path: \"../../extra\")]\n",
        )
        .unwrap();
        std::fs::write(directory.join(&source), "import lib\nimport extra\ndescribe \"separate\":\n  it \"checks\":\n    n = extra.same(lib.greeting())\n").unwrap();
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(0), "{got:?}");
        }
        // Reached and unreached descendants retain the nearest program's
        // imports, rather than the enclosing package's self alias/deps.
        let helper = format!("lib/{folder}/helpers/helpers.lsc");
        let helper_test = format!("lib/{folder}/helpers/helpers.test.lsc");
        let unreached = format!("lib/{folder}/unreached/deeper/deeper.lsc");
        let fixtures = format!("lib/{folder}/fixtures/fixtures.lsc");
        std::fs::create_dir_all(directory.join(&fixtures).parent().unwrap()).unwrap();
        std::fs::write(directory.join(&fixtures), "pub fn value() -> str:\n  \"hi\"\n").unwrap();
        for file in [&helper, &unreached] {
            std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
            std::fs::write(
                directory.join(file),
                "import extra\nimport fixtures\npub fn value() -> str:\n  extra.same(fixtures.value())\n",
            )
            .unwrap();
        }
        std::fs::write(
            directory.join(&helper_test),
            "import extra\nimport fixtures\ndescribe \"helper\":\n  it \"checks\":\n    n = extra.same(fixtures.value())\n",
        )
        .unwrap();
        std::fs::write(directory.join(&source), "import lib\nimport helpers\ndescribe \"separate\":\n  it \"checks\":\n    n = lib.greeting()\n    h = helpers.value()\n").unwrap();
        // The same spellings must also keep finding the nested deps boundary,
        // not merely stop the walk from escaping the package.
        let absolute = format!("{}/", directory.join("lib").display());
        for package in ["lib/", "./lib", "./lib/", absolute.as_str()] {
            let got = run_unchanged(&directory, &["migrate", "--check", package]);
            assert_eq!(got.status, Some(0), "{package}: {got:?}");
            assert!(!got.out().contains("stands aside"), "{package}: {got:?}");
        }
        for package in [".", "./"] {
            let got = run_unchanged(&directory.join("lib"), &["migrate", "--check", package]);
            assert_eq!(got.status, Some(0), "{package}: {got:?}");
            assert!(!got.out().contains("stands aside"), "{package}: {got:?}");
        }
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(0), "{got:?}");
        }
        for file in [&helper, &unreached, &helper_test, &fixtures] {
            let original = std::fs::read(directory.join(file)).unwrap();
            let broken = if file == &helper_test {
                "import extra\ndescribe \"helper\":\n  it \"checks\":\n    n = extra.same(1)\n"
            } else if file == &fixtures {
                "pub fn value() -> str:\n  1\n"
            } else {
                "import extra\nimport fixtures\npub fn value() -> str:\n  extra.same(1)\n"
            };
            std::fs::write(directory.join(file), broken).unwrap();
            for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
                let got = run_unchanged(&directory, args);
                assert_eq!(got.status, Some(1), "{got:?}");
                assert!(got.err().contains(file), "{got:?}");
                assert!(got.err().contains("expected `str`, found `int`"), "{got:?}");
                assert!(got.err().contains("did not migrate"), "{got:?}");
                assert!(!got.out().contains("stands aside"), "{got:?}");
            }
            std::fs::write(directory.join(file), original).unwrap();
        }
        // The following cases exercise the immediate program root alone.
        for file in [&helper, &helper_test, &unreached, &fixtures] {
            std::fs::remove_file(directory.join(file)).unwrap();
        }
        std::fs::write(directory.join(&source), "import lib\nimport extra\ndescribe \"separate\":\n  it \"checks\":\n    n = extra.same(lib.greeting())\n").unwrap();
        // The separate program is still checked, not just left out of the
        // package walk. A type error in its tests still fails.
        let original = std::fs::read(directory.join(&source)).unwrap();
        std::fs::write(
            directory.join(&source),
            "import lib\nimport extra\ndescribe \"separate\":\n  it \"checks\":\n    n = extra.same(1)\n",
        )
        .unwrap();
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(1), "{got:?}");
            assert!(got.err().contains(&format!("{source}:5:")), "{got:?}");
            assert!(got.err().contains("expected `str`, found `int`"), "{got:?}");
        }
        std::fs::write(directory.join(&source), original).unwrap();
        // A real import cycle in its dependency still fails too.
        std::fs::write(directory.join("extra/extra.lsc"), "import extra\npub fn same(s: str) -> str:\n  s\n")
            .unwrap();
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(1), "{got:?}");
            assert!(
                got.err().contains("modules import each other in a cycle, `extra` -> `extra`"),
                "{got:?}"
            );
            assert!(got.err().contains("did not migrate"), "{got:?}");
        }
        // Even without an import, malformed deps.lsc must not be ignored
        // by retaining the enclosing manifest's dependency scope.
        std::fs::write(directory.join(&source), "describe \"separate\":\n  it \"checks\":\n    pass\n")
            .unwrap();
        std::fs::write(directory.join(&deps), "[\n").unwrap();
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(1), "{got:?}");
            assert!(got.err().contains(&format!("{deps}:")), "{got:?}");
            assert!(got.err().contains("did not migrate"), "{got:?}");
        }
        // Empty deps.lsc is a boundary too: standalone file rules no
        // longer inherit the package-member naming exemption.
        std::fs::write(directory.join(&deps), "[]\n").unwrap();
        std::fs::write(directory.join(&source), "fn add_one() -> int:\n  1\n").unwrap();
        for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(1), "{got:?}");
            assert!(got.err().contains("lsc migrate renames snake_case functions"), "{got:?}");
        }
    }
}

/// Both alpha and beta are reached by the package's ordinary imports;
/// beta is reached transitively. Its tests use a dependency no ordinary
/// source needs, and each test calls its own module's function.
fn reached_test_project(name: &str) -> PathBuf {
    recorded_project(
        name,
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", "import alpha\npub fn greeting() -> int:\n  alpha.first()\n"),
            ("lib/alpha/alpha.lsc", "import beta\npub fn first() -> int:\n  beta.second()\n"),
            ("lib/alpha/alpha.test.lsc", "describe \"alpha\":\n  it \"checks\":\n    n = first()\n"),
            ("lib/beta/beta.lsc", "pub(package) fn second() -> int:\n  2\n"),
            (
                "lib/beta/beta.test.lsc",
                "import util\ndescribe \"beta\":\n  it \"checks\":\n    n = util.same(second())\n",
            ),
            ("lib/util/util.lsc", "pub fn same(n: int) -> int:\n  n\n"),
        ],
    )
}

/// Importing a module never loads its own tests. Check reached modules
/// independently too, including one reached only through another module.
#[test]
fn lsc_checks_reached_modules_own_tests() {
    let directory = reached_test_project("reached-tests");
    for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(0), "{got:?}");
    }
    for file in ["lib/alpha/alpha.test.lsc", "lib/beta/beta.test.lsc"] {
        let original = std::fs::read(directory.join(file)).unwrap();
        std::fs::write(directory.join(file), BROKEN_TEST).unwrap();
        for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(1), "{got:?}");
            assert!(got.err().contains(&format!("{file}:3:")), "{got:?}");
            assert!(got.err().contains(&format!("lsc migrate: `lib` did not migrate: {file}:3:")), "{got:?}");
        }
        std::fs::write(directory.join(file), original).unwrap();
    }
}

/// The independent reached-module check keeps real refusals for test-only
/// imports, and passes through --prod rather than always checking as dev.
#[test]
fn lsc_keeps_reached_module_test_refusals() {
    let directory = reached_test_project("reached-test-refusals");
    std::fs::write(
        directory.join("lib/util/util.lsc"),
        "#!/usr/bin/env -S lsc run --memory 64mb\npub fn same(n: int) -> int:\n  n\n",
    )
    .unwrap();
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("lib/util/util.lsc:1:1: error: a `#!` line is allowed only"), "{got:?}");
        assert!(got.err().contains("lsc migrate: `lib` did not migrate: lib/util/util.lsc:1:1:"), "{got:?}");
    }
    std::fs::write(directory.join("lib/util/util.lsc"), "pub fn same(n: int) -> int:\n  n\n").unwrap();
    std::fs::write(
        directory.join("lib/beta/beta.test.lsc"),
        "describe \"beta\":\n  it \"prints\":\n    print(second())\n",
    )
    .unwrap();
    let got = run_unchanged(&directory, &["migrate", "lib"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    for args in [&["migrate", "--prod"][..], &["migrate", "--prod", "--check", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("lib/beta/beta.test.lsc:3:"), "{got:?}");
        assert!(got.err().contains("print"), "{got:?}");
    }
}

/// Only the package manifest declares this external dependency. A member
/// test keeps that scope (and does not resolve its path from lib/alpha).
/// The partial member check must not call the root's log declaration unused.
#[test]
fn lsc_keeps_manifest_dependencies_in_member_tests() {
    let directory = recorded_project(
        "member-manifest-dependency",
        &[
            (
                "lib/package.lsc",
                "Package(\n  name: \"me/lib\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"util\", path: \"../util\")]\n)\n",
            ),
            ("lib/lib.lsc", "import alpha\npub fn greeting[log]() -> int:\n  log(\"hi\")\n  alpha.first()\n"),
            ("lib/alpha/alpha.lsc", "pub fn first() -> int:\n  1\n"),
            (
                "lib/alpha/alpha.test.lsc",
                "import util\ndescribe \"alpha\":\n  it \"checks\":\n    n = util.same(first())\n",
            ),
            ("util/package.lsc", "Package(name: \"me/util\", version: \"0.1.0\")\n"),
            ("util/util.lsc", "pub fn same(n: int) -> int:\n  n\n"),
        ],
    );
    let got = printed(lsc_bound(), &directory, &["pkg", "lock", "lib"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(0), "{got:?}");
    }
    std::fs::write(
        directory.join("lib/alpha/alpha.test.lsc"),
        "import util\ndescribe \"alpha\":\n  it \"checks\":\n    n = util.same(\"wrong\")\n",
    )
    .unwrap();
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("lib/alpha/alpha.test.lsc:4:"), "{got:?}");
        assert!(got.err().contains("did not migrate"), "{got:?}");
        assert!(!got.out().contains("stands aside"), "{got:?}");
    }
}

/// Package membership, not the presence of imports in a module's own
/// sources, decides whether snake_case is warning-only. Both reached
/// and unreached module checks retain that scope and allow recording.
#[test]
fn lsc_keeps_package_members_warning_only() {
    for reached in [false, true] {
        let root_source = if reached {
            "import alpha\npub fn greeting() -> int:\n  alpha.first_value()\n"
        } else {
            LIBRARY
        };
        let directory = recorded_project(
            &format!("package-member-snake-{reached}"),
            &[
                ("lib/package.lsc", PACKAGE),
                ("lib/lib.lsc", root_source),
                ("lib/alpha/alpha.lsc", "pub fn first_value() -> int:\n  1\n"),
                (
                    "lib/alpha/alpha.test.lsc",
                    "describe \"alpha\":\n  it \"checks\":\n    n = first_value()\n",
                ),
            ],
        );
        for args in [&["migrate", "--check"][..], &["migrate", "--check", "lib"], &["migrate", "lib"]] {
            let got = run_unchanged(&directory, args);
            assert_eq!(got.status, Some(0), "{got:?}");
            assert!(
                got.err().contains("warning: function names are camelCase: write `firstValue`"),
                "{got:?}"
            );
            assert!(!got.err().contains("did not migrate"), "{got:?}");
        }
        let old_record = std::fs::read_to_string(directory.join(RECORD)).unwrap();
        let old_record = old_record
            .lines()
            .map(|line| if line.starts_with("lsc = ") { "lsc = \"older\"" } else { line })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(directory.join(RECORD), old_record).unwrap();
        let mut before = files(&directory);
        let got = printed(lsc_bound(), &directory, &["migrate"]);
        assert_eq!(got.status, Some(0), "{got:?}");
        assert!(got.err().contains("recorded lsc "), "{got:?}");
        let mut after = files(&directory);
        assert_ne!(before.remove(RECORD), after.remove(RECORD));
        assert_eq!(before, after, "source files changed: {got:?}");
    }
}

/// Checking an unreached module must run migrate's file rules too, not
/// just the type checker, and return the actual refusal to its package.
#[test]
fn lsc_keeps_file_rule_refusals_in_unreached_modules() {
    let directory = recorded_project(
        "unreached-file-rule",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/gen/gen.lsc", "#!/usr/bin/env -S lsc run --memory 64mb\npub fn generated() -> int:\n  1\n"),
        ],
    );
    for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(
            got.err().contains(
                "lsc migrate: `lib` did not migrate: lib/gen/gen.lsc: its `#!` line spells a size `64mb`"
            ),
            "{got:?}"
        );
        assert!(got.err().contains("which lsc migrate respells `64_mib`"), "{got:?}");
        assert!(!got.out().contains("stands aside"), "{got:?}");
    }
}

/// A package with a test file: lsc's engine checks it with the package,
/// and so does lsc2, as `lsc test` builds the package. That build holds the package's own functions to its
/// package.lsc, and not the runner lsc writes, whose `log` the package
/// does not declare (packages.lsc, `checkDeclared`). A test file with an
/// error fails the set, names the error and changes nothing.
#[test]
fn lsc_checks_a_packages_test_files() {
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
        assert_eq!(got.status, Some(0), "lsc {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    std::fs::write(package.join("lib/lib.test.lsc"), BROKEN_TEST).unwrap();
    for args in [&["migrate", "--check"][..], &["migrate", "lib"]] {
        let got = run_unchanged(&package, args);
        assert_eq!(got.status, Some(1), "lsc {}: {got:?}", args.join(" "));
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
fn lsc_checks_a_folders_test_files() {
    // A program folder, as a browser-health tool's:
    // its main, a module file, a test file and a deps.lsc that only the
    // test's import needs.
    let program = recorded_project(
        "program-tests",
        &[
            ("tool/main.lsc", "fn main[log]():\n  log(greeting())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", TOOL_TEST),
            ("tool/deps.lsc", "[Dep(name: \"util\", path: \"../util\")]\n"),
            ("util/util.lsc", "pub fn twice(s: str) -> str:\n  s + s\n"),
        ],
    );
    for args in [&["migrate", "--check", "tool"][..], &["migrate", "tool"]] {
        let got = run_unchanged(&program, args);
        assert_eq!(got.status, Some(0), "lsc {}: {got:?}", args.join(" "));
        assert!(!got.out().contains("stands aside"), "{got:?}");
        assert!(!got.err().contains("did not migrate"), "{got:?}");
    }
    // The same folder, where the test's import names no module: lsc read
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
            ("tool/main.lsc", "fn main[log]():\n  log(greeting())\n"),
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
fn lsc_fails_a_set_whose_test_files_import_an_old_header() {
    let header = recorded_project(
        "test-import-header",
        &[
            ("tool/main.lsc", "fn main[log]():\n  log(greeting())\n"),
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
        assert_eq!(got.status, Some(1), "lsc {}: {got:?}", args.join(" "));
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
fn lsc_checks_test_files_of_a_library_and_of_several_sources() {
    let library = recorded_project(
        "library-tests",
        &[("libs/text/t.lsc", "pub fn same(s: str) -> str:\n  s\n"), ("libs/text/t.test.lsc", TEXT_TEST)],
    );
    for args in [&["migrate", "--check", "libs/text"][..], &["migrate", "libs/text"]] {
        let got = run_unchanged(&library, args);
        assert_eq!(got.status, Some(0), "lsc {}: {got:?}", args.join(" "));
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
            ("tool/main.lsc", "fn main[log]():\n  log(greeting() + extra())\n"),
            ("tool/greeting.lsc", LIBRARY),
            ("tool/greeting.test.lsc", MIXED_TEST),
            ("more/extra.lsc", "pub fn extra() -> str:\n  \"!\"\n"),
        ],
    );
    for args in
        [&["migrate", "--check", "tool", "more/extra.lsc"][..], &["migrate", "tool", "more/extra.lsc"]]
    {
        let got = run_unchanged(&several, args);
        assert_eq!(got.status, Some(0), "lsc {}: {got:?}", args.join(" "));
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
fn lsc_checks_a_set_of_a_folder_and_a_package_with_test_files() {
    let mixed = recorded_project(
        "mixed-package-tests",
        &[
            ("tool/main.lsc", "fn main[log]():\n  log(greeting() + extra())\n"),
            ("tool/extra.lsc", "pub fn extra() -> str:\n  \"!\"\n"),
            ("tool/extra.test.lsc", MIXED_TEST),
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/lib.test.lsc", "describe \"lib\":\n  it \"greets\":\n    pass\n"),
        ],
    );
    for args in [&["migrate", "--check", "tool", "lib"][..], &["migrate", "tool", "lib"]] {
        let got = run_unchanged(&mixed, args);
        assert_eq!(got.status, Some(0), "lsc {}: {got:?}", args.join(" "));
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
fn lsc_records_nothing_where_a_set_does_not_check() {
    let broken = "fn main[log]():\n  log(1 + \"a\")\n";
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
fn lsc_passes_a_program_of_modules_with_a_snake_case_function() {
    let main = "import util\n\nfn add_one(n: int in 0..10) -> int in 1..11:\n  n + 1\n\nfn main[log]():\n  log(util.twice(add_one(1)))\n";
    let util = "pub fn twice(n: int in 0..20) -> int in 0..40:\n  n * 2\n";
    let directory = scratch("modules-snake-lsc");
    project(&directory, &[("main.lsc", main.into()), ("util/util.lsc", util.into())]);
    assert_eq!(printed(lsc_bound(), &directory, &["migrate", "--record"]).status, Some(0));
    let got = printed(lsc_bound(), &directory, &["migrate"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(got.err().contains("warning: "), "{got:?}");
    assert!(got.err().contains("recorded lsc "), "{got:?}");
}

/// A script whose `#!` line spells a size the old way, which lsc's engine
/// respells and no check reads: lsc2 fails the set, with `--check` too,
/// and records nothing.
#[test]
fn lsc_fails_a_script_whose_header_lsc_would_respell() {
    let script = "#!/usr/bin/env -S lsc run --memory 64mb\nfn main[log]():\n  log(\"hi\")\n";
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
fn lsc_fails_a_lone_file_that_it_links_itself() {
    let snake = "fn where_am_i() -> str:\n  callerLocation()\n\nfn main[log]():\n  log(where_am_i())\n";
    let directory = recorded_project("lone-linked", &[("main.lsc", snake)]);
    for args in [&["migrate"][..], &["migrate", "--check"]] {
        let got = run_unchanged(&directory, args);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("did not migrate: lsc migrate renames snake_case functions"), "{got:?}");
    }
}

/// A name that is not UTF-8, which lsc2's project walks give with U+FFFD
/// (compiler/lsc/modules.lsc, `projectNames` and `unclearName`): lsc walks such a folder and
/// reads such a file by its bytes, and lsc2 would find another entry or
/// none, then record a project with a program it skipped. It stands aside
/// at the entry instead, with `--check` and `--json` too, exits 2 and
/// records nothing. Named sources go to lsc's
/// check, which stands aside at such a `.lsc` file in a module, so a
/// package's module that holds only one is a module no root reaches.
#[cfg(unix)]
#[test]
fn lsc_stands_aside_at_a_name_that_is_not_utf8() {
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
                        .contains(&format!("lsc migrate: `{entry}` did not migrate: lsc stands aside\n")),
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
    assert!(got.out().starts_with(&format!("lib/gen: {aside}")), "{got:?}");
    assert!(got.err().contains("lsc migrate: `lib` did not migrate: lsc stands aside\n"), "{got:?}");
}

/// A record that is not UTF-8 stops lsc2 with lsc's message, before it
/// writes anything.
#[test]
fn lsc_says_what_lsc_says_of_a_record_that_is_not_utf8() {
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
    let text = std::fs::read_to_string(root().join("compiler/lsc/migrate_table.lsc")).unwrap();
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

/// compiler/lsc/migrate_table.lsc, which `merge=union` merges: every line of its list is one whole rule (six
/// tab-separated fields, a known kind, opt-in `true` or `false`, an id and
/// a summary), no id appears twice, and no retired id (`migrateRetired`)
/// is back, so a line a union kept twice or brought back, or a rule
/// written in another form, fails here and is never left out silently.
#[test]
fn the_rule_table_is_one_whole_rule_a_line_with_no_id_twice() {
    let (text, records) = table_records();
    let retired_list = text.split_once("fn migrateRetired() -> List<str>:\n").expect("migrateRetired").1;
    // `[]`, `["a", "b"]` on one line (the formatter joins a short list), or
    // `[` and `]` with one quoted id on each line between: any other form
    // would let the check read no ids and pass.
    let body: Vec<&str> = retired_list.lines().take_while(|l| l.starts_with("  ")).collect();
    let one_line = body.len() == 1 && body[0].starts_with("  [\"") && body[0].ends_with("\"]");
    let retired: Vec<String> = if body == ["  []"] {
        Vec::new()
    } else if one_line {
        // The formatter joins a short list onto one line: `["a", "b"]`.
        body[0][4..body[0].len() - 2].split("\", \"").map(str::to_string).collect()
    } else {
        assert!(
            body.len() >= 2 && body[0] == "  [" && body[body.len() - 1] == "  ]",
            "migrateRetired is `[]`, one line of quoted ids, or one id a line: {body:?}"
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
/// added. The list grows only in a PR that makes lsc make a new migration or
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
/// refused with no release that makes it, until lsc makes it and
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
        "the migration or note {new:?} is new: lsc_bound makes no migration or note, and `migrateAfter` \
         (compiler/lsc/migrate.lsc) marks it done for code pinned from lsc's last Rust release on; first make \
         lsc_bound make it and `migrateAfter` make it due, then add its id to FROZEN_MIGRATION_IDS in that same PR"
    );
}

/// Each rule id that compiler/lsc fires or looks up by name has a line
/// in the table: an id a merge lost, or a rule PR forgot, would make `lsc
/// fix` hold that rule as an unknown migration with no test going red.
#[test]
fn every_rule_the_compiler_names_is_in_the_table() {
    let table = std::fs::read_to_string(root().join("compiler/lsc/migrate_table.lsc")).unwrap();
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(root().join("compiler/lsc")).unwrap() {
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
            (
                "main.lsc",
                "fn greet(who: str) -> str:\n  \"hi \" + who\n\nfn main[log]():\n  log(greet(\"a\"))\n"
                    .into(),
            ),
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
fn lsc_takes_the_pin_for_the_release_the_code_is_from() {
    let directory = pinned_project("pin-clean", PIN_COMMIT);
    let got = run_unchanged(&directory, &["migrate", "--check"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(got.out().contains("lsc migrate: from lsc-2ba86be0 (lightscript.pin), to "), "{got:?}");
    assert!(got.err().contains("recorded nothing (--check)"), "{got:?}");
    let got = printed(lsc_bound(), &directory, &["migrate"]);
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
fn lsc_lets_a_recent_pin_cover_what_a_record_lacks() {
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
fn lsc_suggests_no_hop_back_past_the_pin() {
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
fn lsc_from_takes_any_release_by_its_tag() {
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
fn lsc_check_names_the_fix_rule_for_an_error_it_repairs() {
    let head = "import lsc/json\n\nstruct R:\n  x: int\n\n";
    let bang = format!("{head}fn main[log]():\n  r = R(x: 1)\n  x = json.encode<R>(r)!\n  log(x)\n");
    let dead = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError:\n    return\n  log(e)\n"
    );
    let compound = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError or e == \"\":\n    return\n  log(e)\n"
    );
    let with_else = format!(
        "{head}fn main[log]():\n  r = R(x: 1)\n  e = json.encode<R>(r)\n  if e is json.JsonError:\n    return\n  else:\n    log(e)\n"
    );
    let other = "fn main[log]():\n  x: int = \"a\"\n  log(x)\n";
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

/// Automatic module checks separate standalone test programs, but do not
/// drop ordinary sources or change explicit combined builds.
#[test]
fn lsc_groups_automatic_standalone_test_sources() {
    for folder in ["test", "tests"] {
        let directory = recorded_project(
            &format!("standalone-groups-{folder}"),
            &[
                ("lib/package.lsc", PACKAGE),
                ("lib/lib.lsc", LIBRARY),
                (&format!("lib/{folder}/deps.lsc"), "[Dep(name: \"parent\", path: \"..\")]\n"),
                (
                    &format!("lib/{folder}/test_a.lsc"),
                    "import parent\nfn main[log]():\n  log(parent.greeting())\n",
                ),
                (
                    &format!("lib/{folder}/test_b.lsc"),
                    "import parent\nfn main[log]():\n  log(parent.greeting())\n",
                ),
                (&format!("lib/{folder}/helper.lsc"), "pub fn first() -> str:\n  second()\n"),
                (&format!("lib/{folder}/second.lsc"), "pub fn second() -> str:\n  \"ok\"\n"),
            ],
        );
        #[cfg(unix)]
        let link = directory.join("source-link");
        #[cfg(unix)]
        std::os::unix::fs::symlink("lib/lib.lsc", &link).unwrap();
        let absolute = directory.join("lib").to_string_lossy().into_owned();
        for args in [
            vec!["migrate", "--check"],
            vec!["migrate", "--check", "lib"],
            vec!["migrate", "--check", "./lib/"],
            vec!["migrate", "--check", absolute.as_str()],
        ] {
            let got = run_unchanged(&directory, &args);
            assert_eq!(got.status, Some(0), "{folder} {args:?}: {got:?}");
            assert!(!got.out().contains("stands aside"), "{got:?}");
        }
        #[cfg(unix)]
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("lib/lib.lsc"));
        // Explicit directory inputs still mean a single combined program.
        let explicit = format!("lib/{folder}");
        let got = run_unchanged(&directory, &["migrate", "--check", &explicit]);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("main"), "{got:?}");
        // Either standalone main's type error must fail, without writes.
        for name in ["test_a.lsc", "test_b.lsc", "second.lsc"] {
            let path = directory.join(&explicit).join(name);
            let original = std::fs::read(&path).unwrap();
            let broken = if name == "second.lsc" {
                "pub fn second() -> str:\n  1\n"
            } else {
                "fn main():\n  n: int = \"wrong\"\n"
            };
            std::fs::write(&path, broken).unwrap();
            let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
            assert_eq!(got.status, Some(1), "{folder}/{name}: {got:?}");
            assert!(got.err().contains(name), "{got:?}");
            std::fs::write(&path, original).unwrap();
        }
        // An unused ordinary source is still checked, not silently omitted.
        std::fs::write(directory.join(&explicit).join("unused.lsc"), "pub fn unused() -> int:\n  \"bad\"\n")
            .unwrap();
        let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
        assert_eq!(got.status, Some(1), "{got:?}");
        assert!(got.err().contains("unused.lsc"), "{got:?}");
    }
}

/// Nested partial modules retain the separate program's sibling imports.
#[test]
fn lsc_keeps_nested_automatic_source_scope() {
    let directory = recorded_project(
        "standalone-nested",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/test/deps.lsc", "[Dep(name: \"parent\", path: \"..\")]\n"),
            (
                "lib/test/test_a.lsc",
                "import parent\nimport helper\nfn main[log]():\n  log(parent.greeting() + helper.value())\n",
            ),
            ("lib/test/test_b.lsc", "import parent\nfn main[log]():\n  log(parent.greeting())\n"),
            ("lib/test/helper/value.lsc", "import sibling\npub fn value() -> str:\n  sibling.value()\n"),
            ("lib/test/sibling/value.lsc", "pub fn value() -> str:\n  \"ok\"\n"),
            ("lib/test/fixtures/unused.lsc", "import sibling\npub fn unused() -> str:\n  sibling.value()\n"),
        ],
    );
    let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    for name in ["helper/value.lsc", "fixtures/unused.lsc"] {
        let path = directory.join("lib/test").join(name);
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, "pub fn value() -> str:\n  1\n").unwrap();
        let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
        assert_eq!(got.status, Some(1), "{name}: {got:?}");
        assert!(got.err().contains(name), "{got:?}");
        std::fs::write(&path, original).unwrap();
    }
}

/// Actual folder test builds and one-program tests directories remain combined.
#[test]
fn lsc_keeps_automatic_combined_test_build_errors() {
    for (name, extra, expected) in [
        ("blocks", "describe \"checks\":\n  it \"passes\":\n    pass\n", "main"),
        ("forbidden-main", "fn main():\n  pass\n", ".test.lsc"),
    ] {
        let directory = recorded_project(
            name,
            &[
                ("lib/package.lsc", PACKAGE),
                ("lib/lib.lsc", LIBRARY),
                ("lib/test/deps.lsc", "[Dep(name: \"parent\", path: \"..\")]\n"),
                ("lib/test/test_a.lsc", "import parent\nfn main[log]():\n  log(parent.greeting())\n"),
                ("lib/test/test_b.lsc", "import parent\nfn main[log]():\n  log(parent.greeting())\n"),
                ("lib/test/check.test.lsc", extra),
            ],
        );
        let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
        assert_eq!(got.status, Some(1), "{name}: {got:?}");
        assert!(got.err().contains(expected), "{got:?}");
    }
    let directory = recorded_project(
        "one-program-tests-combined",
        &[
            ("lib/package.lsc", PACKAGE),
            ("lib/lib.lsc", LIBRARY),
            ("lib/tests/deps.lsc", "[Dep(name: \"parent\", path: \"..\")]\n"),
            ("lib/tests/test_a.lsc", "import parent\nfn main[log]():\n  log(parent.greeting() + helper())\n"),
            ("lib/tests/helper.lsc", "fn helper() -> str:\n  \"ok\"\n"),
        ],
    );
    // No package manifest: this reaches migrateCheckModule's testDirOf branch.
    // The main calls a sibling's function without an import, requiring one build.
    let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert!(!got.out().contains("stands aside"), "{got:?}");
    std::fs::write(directory.join("lib/tests/helper.lsc"), "fn helper() -> str:\n  1\n").unwrap();
    let got = run_unchanged(&directory, &["migrate", "--check", "lib"]);
    assert_eq!(got.status, Some(1), "{got:?}");
    assert!(got.err().contains("helper.lsc"), "{got:?}");
}
