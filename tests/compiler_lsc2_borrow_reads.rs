//! Borrowed element locals (compiler/lsc2/borrow_fields.lsc, element
//! locals): a plain `x = r.get(i) ?: fallback` borrows the element
//! where the list's buffer holds it, with no copy and no counts, where
//! nothing in `x`'s scope can write the list (`LSC_BORROW_ELEMENTS`).
//!
//! 1. Each way the rule can go wrong, planted, must fail. lsc2's
//!    `--plant-heap-bug` (compiler/lsc2/checked_heap.lsc) takes two kinds
//!    for this test: `borrow-writes` borrows a field or an element whatever
//!    its scope writes of the field or the list, and `borrow-owned`
//!    releases a borrowed element at its scope's end as if it held
//!    references of its own, as a moved, returned or captured one would be.
//!    Each fixture of tests/compiler_lsc2_borrow_reads/ that breaks one
//!    rule, built with its kind and `--checked-heap`, stops, crashes or prints otherwise than its
//!    build without the plant, which prints `PLANTS`' expected lines and
//!    exits 0 under `--checked-heap`:
//!    - index-write.lsc: the same element replaced in scope (`now xs[0] =`);
//!    - push.lsc: the list grown in scope, which moves its buffer;
//!    - mut-pass.lsc: the list changed by a `mut` callee in scope;
//!    - pop.lsc: the element popped off the list's end in scope;
//!    - returned.lsc, pushed.lsc and captured.lsc: the element returned,
//!      pushed into another list, and captured by a task, each of which
//!      takes a count of its own.
//!
//!    Under `LSC_BORROW_ELEMENTS=check` with `borrow-writes`, index-write.lsc,
//!    push.lsc, mut-pass.lsc and pop.lsc (the element popped off the list's
//!    end, which keeps its buffer) each exit non-zero with "an element changed
//!    under its borrowed local" on stderr: the check compares the element
//!    where the list holds it, and stops where the list holds another
//!    buffer (one that grew, or was replaced), whose old one it never reads,
//!    or no longer holds the element's index (one popped off its end).
//! 2. An element local that lives across an `await` while a task grows and
//!    writes its own copy of the list (across-await.lsc) borrows, and runs
//!    as its plain build does under `--checked-heap=widen:<seed>`, with
//!    `LSC_BORROW_ELEMENTS` on and off.
//! 3. `LSC_BORROW_FIELDS_REPORT` counts across-await.lsc's element local as
//!    borrowed, so a rule that silently stops firing fails here.
//! 4. The field locals' `check` (`LSC_BORROW_FIELDS=check`): field-write.lsc's
//!    field local, chosen by `borrow-writes` though its field is replaced in
//!    scope, stops with "a field changed under its borrowed local"; its plain
//!    build prints `name 0` and `1`.

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc2::{cpu_limit, lsc2};

/// The CPU time one build or one run may take.
const RUN_LIMIT: Duration = Duration::from_secs(60);

/// Each fixture that breaks a rule under its plant, the plant's kind, and
/// what its build without the plant prints.
const PLANTS: &[(&str, &str, &str)] = &[
    ("tests/compiler_lsc2_borrow_reads/index-write.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc2_borrow_reads/push.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc2_borrow_reads/mut-pass.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc2_borrow_reads/pop.lsc", "borrow-writes", "name 1\nname 1\n1\n"),
    ("tests/compiler_lsc2_borrow_reads/returned.lsc", "borrow-owned", "name 0\n2\n"),
    ("tests/compiler_lsc2_borrow_reads/pushed.lsc", "borrow-owned", "1\n2\n"),
    ("tests/compiler_lsc2_borrow_reads/captured.lsc", "borrow-owned", "name 1 tag 1\n2\n"),
];

/// Part 2's and part 3's fixture, and what it prints.
const ACROSS_AWAIT: (&str, &str) = ("tests/compiler_lsc2_borrow_reads/across-await.lsc", "name 0\n103\n");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-borrow-reads")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// lsc2's dev build of `source`, relative to the repository, into `out`
/// with `words` before the source and `env` set, with its own build cache
/// in `cache`; it must succeed. Its output, for the report.
fn built(cache: &Path, env: &[(&str, &str)], words: &[&str], source: &str, out: &Path) -> Output {
    let mut command = Command::new(lsc2());
    command
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", cache)
        .envs(env.iter().copied())
        .args(["--scheduled", "--dev", "--target", "x86_64-linux"])
        .args(words)
        .arg(source)
        .arg("-o")
        .arg(out);
    let what = format!("lsc2 {} {source}", words.join(" "));
    let output = cpu_limit::run(&mut command, RUN_LIMIT).unwrap_or_else(|error| panic!("{what} {error}"));
    assert!(
        output.status.success(),
        "{what}: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

/// A run of `program` within `RUN_LIMIT`, with no stdin.
fn run(program: &Path) -> Output {
    cpu_limit::run_group(Command::new(program).stdin(Stdio::null()), RUN_LIMIT)
        .unwrap_or_else(|error| panic!("{} {error}", program.display()))
}

/// A run of a planted build within `RUN_LIMIT`: a fault signal is one way
/// its broken rule may show, so the run keeps it rather than failing the
/// test (`run_keeping_faults`).
fn run_planted(program: &Path) -> Output {
    cpu_limit::run_keeping_faults(Command::new(program).stdin(Stdio::null()), RUN_LIMIT)
        .unwrap_or_else(|error| panic!("{} {error}", program.display()))
}

#[test]
fn each_planted_rule_break_fails_and_its_plain_build_runs_clean() {
    let directory = scratch("plants");
    let cache = directory.join("cache");
    for (source, kind, expected) in PLANTS {
        let name = Path::new(source).file_stem().unwrap().to_string_lossy().to_string();
        let plain = directory.join(format!("{name}-plain"));
        built(&cache, &[], &["--checked-heap"], source, &plain);
        let ran = run(&plain);
        assert!(
            ran.status.success() && String::from_utf8_lossy(&ran.stdout) == *expected,
            "{source}, built with --checked-heap and no plant: {:?}\nstdout:\n{}\nstderr:\n{}",
            ran.status,
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        let planted = directory.join(format!("{name}-{kind}"));
        built(&cache, &[], &["--checked-heap", "--plant-heap-bug", kind], source, &planted);
        let broke = run_planted(&planted);
        assert!(
            !broke.status.success() || String::from_utf8_lossy(&broke.stdout) != *expected,
            "{source}, built with --plant-heap-bug {kind}, ran as its plain build: the plant no longer reaches the rule, or the check no longer sees it\nstdout:\n{}",
            String::from_utf8_lossy(&broke.stdout)
        );
    }
}

/// The fixtures whose plant is `borrow-writes`, which `check` must stop.
const CHECK_STOPS: &[&str] = &[
    "tests/compiler_lsc2_borrow_reads/index-write.lsc",
    "tests/compiler_lsc2_borrow_reads/push.lsc",
    "tests/compiler_lsc2_borrow_reads/mut-pass.lsc",
    "tests/compiler_lsc2_borrow_reads/pop.lsc",
];

#[test]
fn check_stops_each_planted_write_with_its_line() {
    let directory = scratch("check");
    let cache = directory.join("cache");
    for source in CHECK_STOPS {
        let name = Path::new(source).file_stem().unwrap().to_string_lossy().to_string();
        let out = directory.join(format!("{name}-check"));
        built(
            &cache,
            &[("LSC_BORROW_ELEMENTS", "check")],
            &["--plant-heap-bug", "borrow-writes"],
            source,
            &out,
        );
        let ran = run_planted(&out);
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert!(
            !ran.status.success() && stderr.contains("an element changed under its borrowed local"),
            "{source}, built with LSC_BORROW_ELEMENTS=check and --plant-heap-bug borrow-writes: {:?}, and no stop line\nstdout:\n{}\nstderr:\n{stderr}",
            ran.status,
            String::from_utf8_lossy(&ran.stdout)
        );
    }
}

/// The field locals' `check` (`LSC_BORROW_FIELDS=check`, live on main),
/// which no run-time test stopped before: field-write.lsc's field local,
/// chosen by `--plant-heap-bug borrow-writes` though its field is replaced
/// in scope, stops the program with its line; its plain build prints
/// `name 0` and `1`.
const FIELD_WRITE: &str = "tests/compiler_lsc2_borrow_reads/field-write.lsc";

#[test]
fn field_check_stops_a_planted_field_write() {
    let directory = scratch("field-check");
    let cache = directory.join("cache");
    let plain = directory.join("field-write-plain");
    built(&cache, &[], &[], FIELD_WRITE, &plain);
    let ran = run(&plain);
    assert!(
        ran.status.success() && String::from_utf8_lossy(&ran.stdout) == "name 0\n1\n",
        "{FIELD_WRITE}, its plain build: {:?}\nstdout:\n{}\nstderr:\n{}",
        ran.status,
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let out = directory.join("field-write-check");
    built(
        &cache,
        &[("LSC_BORROW_FIELDS", "check")],
        &["--plant-heap-bug", "borrow-writes"],
        FIELD_WRITE,
        &out,
    );
    let ran = run_planted(&out);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(
        !ran.status.success() && stderr.contains("a field changed under its borrowed local"),
        "{FIELD_WRITE}, built with LSC_BORROW_FIELDS=check and --plant-heap-bug borrow-writes: {:?}, and no stop line\nstdout:\n{}\nstderr:\n{stderr}",
        ran.status,
        String::from_utf8_lossy(&ran.stdout)
    );
}

#[test]
fn an_element_local_across_an_await_runs_as_its_plain_build() {
    let directory = scratch("await");
    let cache = directory.join("cache");
    let (source, expected) = ACROSS_AWAIT;
    for mode in ["on", "off"] {
        for words in [vec![], vec!["--checked-heap=widen:7"], vec!["--checked-heap=widen:11"]] {
            let out = directory.join(format!("await-{mode}-{}", words.len()));
            built(&cache, &[("LSC_BORROW_ELEMENTS", mode)], &words, source, &out);
            let ran = run(&out);
            assert!(
                ran.status.success() && String::from_utf8_lossy(&ran.stdout) == expected,
                "{source}, LSC_BORROW_ELEMENTS={mode} {}: {:?}\nstdout:\n{}\nstderr:\n{}",
                words.join(" "),
                ran.status,
                String::from_utf8_lossy(&ran.stdout),
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
}

#[test]
fn the_report_counts_the_element_local_as_borrowed() {
    let directory = scratch("report");
    let (source, _) = ACROSS_AWAIT;
    // `lsc build` prints the report (compiler/lsc2/build.lsc,
    // `printBorrowReport`), with no cache to give the build back.
    let mut command = Command::new(lsc2());
    command
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BORROW_FIELDS_REPORT", "1")
        .env("LSC_BUILD_CACHE", "off")
        .args(["build", "--dev"])
        .arg(source)
        .arg("-o")
        .arg(directory.join("report"));
    let output =
        cpu_limit::run(&mut command, RUN_LIMIT).unwrap_or_else(|error| panic!("lsc2 build {source} {error}"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "lsc2 build {source}: {:?}\n{stderr}", output.status);
    let line = stderr
        .lines()
        .find(|line| line.starts_with("lsc borrow-fields elements:"))
        .unwrap_or_else(|| panic!("{source}: no `lsc borrow-fields elements:` line\n{stderr}"));
    assert!(line.contains(" 1 borrowed,"), "{source}: its element local is no longer borrowed: `{line}`");
}
