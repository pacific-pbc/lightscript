//! `lsc check` and `lsc build` name a place only in the program being
//! checked, never in a file of lsc's own sources.
//!
//! The program caches key a release lsc by its semantic digest, which
//! leaves out the comments of its sources and so the line numbers of
//! compiler/ (compiler/lsc/build_cache.lsc, `ownBuildIdentity`). That holds
//! only while no message, help line or cached warning a user sees carries a
//! place in a compiler source: a comment line deleted from one of them would
//! then give another message under an unchanged identity. A byte-compare of
//! two compilers, one from the tree and one with the first comment line of
//! each compiler file that makes diagnostics deleted, found the fixtures'
//! check and build output identical, error and warning, with a cache hit of
//! the second compiler on the first's entries too.
//!
//! This test keeps it so, from the one compiler it runs: the fixtures in
//! tests/diag_positions/ hit sixteen kinds of error and warning, most with a
//! help line and a doc topic, and
//!
//! 1. each fixture's `lsc check` and prod `lsc build` print the text its
//!    entry in `EXPECTED` names (its error or warning, and where it has one
//!    its doc topic), so a fixture that stops hitting its kind, or hits
//!    another, fails here;
//! 2. no place in what the three commands print is in a file but the
//!    program's own `main.lsc`, and a `main.lsc:<line>` is a line the
//!    fixture has: a `<path>.lsc:<line>` for another path, or a `main.lsc`
//!    line past the fixture's end (lsc's own entry file is a `main.lsc`
//!    under the program's folder in a trace), is a leak of a compiler
//!    source's, or a carried file's, position, which this test refuses: the
//!    semantic digest keys by neither the comments nor the lines of compiler
//!    sources, and no message should name a carried file's place either;
//! 3. a second run in the same cache prints what the first printed, and a
//!    build that ended with exit 0 and so kept its warnings is a cache hit
//!    the second time (`lsc build: cache hit`, with the cache lines set
//!    aside in the comparison), so a warning a cache hit gives is the one
//!    the miss gave.
//!
//! Not covered: an internal error of lsc's own (`internal error: ...`, a
//! stand-aside, a message of the node target). No fixture can make an
//! internal error, since compiler/lsc has no switch or test-only path that
//! forces one: its `LSC_TEST_*` variables set the check cache's and the
//! tester's knobs and run.lsc's own faults (a build's folder, its start, its
//! image), and `--plant-trap` plants a run-time trap in a program's code,
//! none of which makes a diagnostic's internal error; whether
//! `asideIsError`'s test mode can force a stand-aside is not settled here. Each such message is written in code a
//! program text has to reach by a case the compiler already handles, so one
//! that appears is a bug to fix, and its fixture goes in this list then. And
//! the scan finds only the shape `<path>.lsc:<digits>`.

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

use cpu_limit::CheckedOutput;

/// The fixtures, in tests/diag_positions/: `<name>.src`, each the text of a
/// program's `main.lsc` that hits one kind of error or warning.
fn fixtures() -> Vec<(String, String)> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/diag_positions");
    let mut found: Vec<(String, String)> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "src"))
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect();
    found.sort();
    found
}

/// A folder of its own for one fixture, with its `main.lsc`.
fn folder(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("diag-positions").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What each fixture prints, by its name: the texts its `check` and prod
/// build print (the error or warning, and its doc topic where it shows one).
const EXPECTED: [(&str, &[&str]); 16] = [
    ("duplicate_definition", &["function `f` is defined twice"]),
    ("lex_error", &["expected a new line, found `@`"]),
    ("library_method_arguments", &["unknown method `text` for", "lsc doc optional"]),
    ("missing_capability", &["`fs.readBytes` needs `fs.read`", "lsc doc capabilities"]),
    ("missing_import", &["`import lsc/nosuchpackage` names no module"]),
    ("mut_on_an_int", &["`mut` is for a struct", "lsc doc values"]),
    ("naming_warnings", &["function names are camelCase", "parameter names are snake_case"]),
    ("overflow_proof", &["cannot prove that the value fits in `int in 0..10`", "lsc doc integers"]),
    ("parse_error", &["expected a name, found `:`"]),
    ("print_in_prod", &["`print` is for dev builds"]),
    ("return_type", &["expected `int`, found `str`"]),
    ("type_mismatch", &["expected `int`, found `str`"]),
    ("unhandled_error", &["found `Failed | int`"]),
    ("unknown_name", &["unknown name `nope`"]),
    ("unused_capability", &["`main` holds `env` and never uses it"]),
    ("wrong_arguments", &["`f` takes 1 arguments, found 2"]),
];

/// The settings of lsc's caches a test's environment may hold, which this
/// test unsets (most of tests/compiler_lsc_home.rs's `CACHE_SETTINGS`, with
/// the run cache's log and read layer and the build cache's read layer).
const CACHE_SETTINGS: [&str; 11] = [
    "LSC_RUN_CACHE",
    "LSC_RUN_CACHE_LOG",
    "LSC_RUN_CACHE_READ",
    "LSC_BUILD_CACHE",
    "LSC_BUILD_CACHE_LOG",
    "LSC_BUILD_CACHE_READ",
    "LSC_CACHE_IDENTITY",
    "LSC_CHECK_CACHE",
    "LSC_LOWER_CACHE",
    "LSC_LINK_CACHE",
    "LSC_UNIT_CACHE",
];

/// What `lsc <args>` printed in `dir`, standard output and error as written,
/// and its exit status: the cache in `dir/cache` with its log on, lsc's own
/// fix and log off, and the caches' own settings unset.
fn printed(dir: &std::path::Path, args: &[&str]) -> String {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir);
    for name in CACHE_SETTINGS {
        command.env_remove(name);
    }
    let out = command
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_RUN_CACHE_LOG", "1")
        .args(args)
        .checked_output();
    format!(
        "{}{}exit {}\n",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
        out.status.code().unwrap_or(-1)
    )
}

/// `text` without the cache's own lines (`lsc build: cache hit`, `miss`).
fn without_cache_lines(text: &str) -> String {
    text.lines()
        .filter(|l| !(l.starts_with("lsc build: cache ") || l.starts_with("lsc check: cache ")))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// Each `<path>.lsc:<digits>` in `text` whose path is not `main.lsc`, and
/// each `main.lsc:<digits>` whose line is past `lines`, the lines of the
/// program.
fn foreign_places(text: &str, lines: usize) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(".lsc:") {
        let end = from + at + ".lsc".len();
        from = end + 1;
        if !bytes.get(end + 1).is_some_and(|b| b.is_ascii_digit()) {
            continue;
        }
        let start = text[..end]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_./-".contains(c)))
            .map_or(0, |i| i + 1);
        let path = &text[start..end];
        if path == "main.lsc" {
            let digits: String = text[end + 1..].chars().take_while(char::is_ascii_digit).collect();
            if digits.parse::<usize>().map_or(true, |n| n > lines) {
                found.push(format!("{path}:{digits}"));
            }
        } else {
            found.push(path.to_string());
        }
    }
    found
}

#[test]
fn diagnostics_name_no_place_in_lscs_own_sources() {
    let fixtures = fixtures();
    let names: Vec<&str> = fixtures.iter().map(|(name, _)| name.as_str()).collect();
    let expected: Vec<&str> = EXPECTED.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, expected, "the fixtures and EXPECTED name different programs");
    for ((name, source), (_, texts)) in fixtures.iter().zip(EXPECTED) {
        let dir = folder(name, source);
        let lines = source.lines().count();
        for (kind, args) in [
            ("check", vec!["check", "main.lsc"]),
            ("dev build", vec!["build", "--dev", "main.lsc", "-o", "dev"]),
            ("prod build", vec!["build", "main.lsc", "-o", "prod"]),
        ] {
            let first = printed(&dir, &args);
            // A dev build takes `print`: only `check` and the prod build say what
            // the fixture is for.
            if kind != "dev build" {
                for text in texts {
                    assert!(first.contains(text), "{name}'s {kind} lacks `{text}`:\n{first}");
                }
            }
            let foreign = foreign_places(&first, lines);
            assert!(foreign.is_empty(), "{name}'s {kind} names a place in {foreign:?}:\n{first}");
            let second = printed(&dir, &args);
            assert_eq!(
                without_cache_lines(&first),
                without_cache_lines(&second),
                "{name}'s {kind} printed otherwise the second time, in the same cache"
            );
            if kind != "check" && first.ends_with("exit 0\n") {
                assert!(
                    second.lines().any(|l| l == "lsc build: cache hit"),
                    "{name}'s {kind} exited 0 but its second build was no cache hit:\n{second}"
                );
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// The scan finds a place in another file, and a `main.lsc` line past the
/// program's end, and only those.
#[test]
fn the_scan_finds_a_foreign_place() {
    let none = Vec::<String>::new();
    assert_eq!(foreign_places("main.lsc:4:3: error: x\n  at f (main.lsc:2)", 5), none);
    assert_eq!(
        foreign_places("main.lsc:4:3: error: x (compiler/lsc/typer.lsc:812)", 5),
        ["compiler/lsc/typer.lsc"]
    );
    assert_eq!(foreign_places("at lsc::json::f (lsc/json/parse.lsc:16)", 5), ["lsc/json/parse.lsc"]);
    // lsc's own entry file is `main.lsc` in a trace named from the program's folder.
    assert_eq!(foreign_places("at main (main.lsc:610)", 3), ["main.lsc:610"]);
    assert_eq!(foreign_places("at main (main.lsc:3)", 3), none);
    assert_eq!(foreign_places("a note about .lsc: files, and lsc.lsc", 5), none);
}
