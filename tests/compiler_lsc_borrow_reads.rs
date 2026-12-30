//! Borrowed element locals (compiler/lsc/borrow_fields.lsc, element
//! locals): a plain `x = r.get(i) ?: fallback` borrows the element
//! where the list's buffer holds it, with no copy and no counts, where
//! nothing in `x`'s scope can write the list (`LSC_BORROW_ELEMENTS`).
//!
//! 1. Each way the rule can go wrong, planted, must fail. lsc's
//!    `--plant-heap-bug` (compiler/lsc/checked_heap.lsc) takes two kinds
//!    for this test: `borrow-writes` borrows a field or an element whatever
//!    its scope writes of the field or the list, and `borrow-owned`
//!    releases a borrowed element at its scope's end as if it held
//!    references of its own, as a moved, returned or captured one would be.
//!    Each fixture of tests/compiler_lsc_borrow_reads/ that breaks one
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
//! 5. An element local whose `?:` fallback is an inlined block call that
//!    lowers inner aggregate `decl`s (inlined-fallback.lsc), including a
//!    nested element local, builds and prints its expected lines under
//!    `--checked-heap` with `LSC_BORROW_ELEMENTS` on, off and check.
//! 6. With `LSC_BORROW_FIELDS_INTRA_FILE` unset (default `on`), a multi-file
//!    program (`intra-file-explicit-context/`) that passes `mut s: State`
//!    across a file boundary alongside an explicit non-`mut` read-only
//!    context parameter `ctx: Facts` reports the explicit context field read
//!    as borrowed and the cross-file `mut` struct field read as
//!    `written in scope` (`1 borrowed`, `1 written in scope`); under the
//!    `LSC_BORROW_FIELDS_INTRA_FILE=off` kill switch, both are borrowed
//!    (`2 borrowed`, `0 written in scope`); both builds print the expected
//!    lines under `--checked-heap`.

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc::{cpu_limit, lsc};

/// The CPU time one build or one run may take.
const RUN_LIMIT: Duration = Duration::from_secs(60);

/// Each fixture that breaks a rule under its plant, the plant's kind, and
/// what its build without the plant prints.
const PLANTS: &[(&str, &str, &str)] = &[
    ("tests/compiler_lsc_borrow_reads/index-write.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc_borrow_reads/push.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc_borrow_reads/mut-pass.lsc", "borrow-writes", "name 0\n1\n"),
    ("tests/compiler_lsc_borrow_reads/pop.lsc", "borrow-writes", "name 1\nname 1\n1\n"),
    ("tests/compiler_lsc_borrow_reads/returned.lsc", "borrow-owned", "name 0\n2\n"),
    ("tests/compiler_lsc_borrow_reads/pushed.lsc", "borrow-owned", "1\n2\n"),
    ("tests/compiler_lsc_borrow_reads/captured.lsc", "borrow-owned", "name 1 tag 1\n2\n"),
];

/// Part 2's and part 3's fixture, and what it prints.
const ACROSS_AWAIT: (&str, &str) = ("tests/compiler_lsc_borrow_reads/across-await.lsc", "name 0\n103\n");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-borrow-reads")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// lsc's dev build of `source`, relative to the repository, into `out`
/// with `words` before the source and `env` set, with its own build cache
/// in `cache`; it must succeed. Its output, for the report.
fn built(cache: &Path, env: &[(&str, &str)], words: &[&str], source: &str, out: &Path) -> Output {
    let mut command = Command::new(lsc());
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
    let what = format!("lsc {} {source}", words.join(" "));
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
    "tests/compiler_lsc_borrow_reads/index-write.lsc",
    "tests/compiler_lsc_borrow_reads/push.lsc",
    "tests/compiler_lsc_borrow_reads/mut-pass.lsc",
    "tests/compiler_lsc_borrow_reads/pop.lsc",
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
const FIELD_WRITE: &str = "tests/compiler_lsc_borrow_reads/field-write.lsc";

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
    // `lsc build` prints the report (compiler/lsc/build.lsc,
    // `printBorrowReport`), with no cache to give the build back.
    let mut command = Command::new(lsc());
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
        cpu_limit::run(&mut command, RUN_LIMIT).unwrap_or_else(|error| panic!("lsc build {source} {error}"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "lsc build {source}: {:?}\n{stderr}", output.status);
    let line = stderr
        .lines()
        .find(|line| line.starts_with("lsc borrow-fields elements:"))
        .unwrap_or_else(|| panic!("{source}: no `lsc borrow-fields elements:` line\n{stderr}"));
    assert!(line.contains(" 1 borrowed,"), "{source}: its element local is no longer borrowed: `{line}`");
}

/// An element local whose `?:` fallback contains an inlined block-parameter
/// call that lowers an inner aggregate `decl` (including a nested borrowed
/// element local): the inner `decl` must not clobber the outer `decl`'s
/// `borrow_given` / `borrow_get` / `borrow_check` scratch fields.
const INLINED_FALLBACK: (&str, &str) = (
    "tests/compiler_lsc_borrow_reads/inlined-fallback.lsc",
    "extra:one:t:1,t:2\nempty:b\nextra:one:t:1,t:2\nalt:zero\n",
);

#[test]
fn an_element_local_with_an_inlined_fallback_keeps_its_borrow() {
    let directory = scratch("inlined-fallback");
    let cache = directory.join("cache");
    let (source, expected) = INLINED_FALLBACK;
    for mode in ["on", "off", "check"] {
        let out = directory.join(format!("inlined-fallback-{mode}"));
        built(&cache, &[("LSC_BORROW_ELEMENTS", mode)], &["--checked-heap"], source, &out);
        let ran = run(&out);
        assert!(
            ran.status.success() && String::from_utf8_lossy(&ran.stdout) == expected,
            "{source}, LSC_BORROW_ELEMENTS={mode} --checked-heap: {:?}\nstdout:\n{}\nstderr:\n{}",
            ran.status,
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

/// Multi-file fixture passing `mut s: State` across a sibling `.lsc` file
/// alongside an explicit non-`mut` read-only context parameter `ctx: Facts`.
const INTRA_FILE_EXPLICIT_CONTEXT: (&str, &str) =
    ("tests/compiler_lsc_borrow_reads/intra-file-explicit-context", "t0,t1\nn0,n1\n2\n");

#[test]
fn explicit_readonly_context_borrows_under_default_on_intra_file_mode() {
    let directory = scratch("intra-file-explicit-context");
    let (source, expected) = INTRA_FILE_EXPLICIT_CONTEXT;

    // Default (unset `LSC_BORROW_FIELDS_INTRA_FILE` -> `on`): `ctx.tags` is
    // borrowed while `s.names` across the sibling `mut` call is conservatively
    // `written in scope`.
    let default_bin = directory.join("default-on");
    let mut default_cmd = Command::new(lsc());
    default_cmd
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", directory.join("cache-on"))
        .env("LSC_BORROW_FIELDS_REPORT", "1")
        .env("LSC_BUILD_CACHE", "off")
        .env_remove("LSC_BORROW_FIELDS_INTRA_FILE")
        .args(["build", "--dev", "--checked-heap"])
        .arg(source)
        .arg("-o")
        .arg(&default_bin);
    let default_out = cpu_limit::run(&mut default_cmd, RUN_LIMIT)
        .unwrap_or_else(|error| panic!("lsc build {source} (default on) {error}"));
    let default_stderr = String::from_utf8_lossy(&default_out.stderr);
    assert!(
        default_out.status.success(),
        "lsc build {source} (default on): {:?}\n{default_stderr}",
        default_out.status
    );
    let default_line = default_stderr
        .lines()
        .find(|line| line.starts_with("lsc borrow-fields: "))
        .unwrap_or_else(|| panic!("{source}: no `lsc borrow-fields:` line\n{default_stderr}"));
    assert!(
        default_line.contains(" 2 counted, 1 borrowed,") && default_line.ends_with(", 1 written in scope"),
        "{source} (default intra-file on): expected explicit ctx borrowed and cross-file mut written in scope, got `{default_line}`"
    );
    let ran_default = run(&default_bin);
    assert!(
        ran_default.status.success() && String::from_utf8_lossy(&ran_default.stdout) == expected,
        "{source} (default on, --checked-heap): {:?}\nstdout:\n{}\nstderr:\n{}",
        ran_default.status,
        String::from_utf8_lossy(&ran_default.stdout),
        String::from_utf8_lossy(&ran_default.stderr)
    );

    // Kill switch (`LSC_BORROW_FIELDS_INTRA_FILE=off`): cross-file write
    // summaries prove `siblingBump` writes only `s.count`, so both field reads
    // borrow (`2 borrowed`, `0 written in scope`).
    let off_bin = directory.join("kill-switch-off");
    let mut off_cmd = Command::new(lsc());
    off_cmd
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", directory.join("cache-off"))
        .env("LSC_BORROW_FIELDS_REPORT", "1")
        .env("LSC_BUILD_CACHE", "off")
        .env("LSC_BORROW_FIELDS_INTRA_FILE", "off")
        .args(["build", "--dev", "--checked-heap"])
        .arg(source)
        .arg("-o")
        .arg(&off_bin);
    let off_out = cpu_limit::run(&mut off_cmd, RUN_LIMIT)
        .unwrap_or_else(|error| panic!("lsc build {source} (off) {error}"));
    let off_stderr = String::from_utf8_lossy(&off_out.stderr);
    assert!(off_out.status.success(), "lsc build {source} (off): {:?}\n{off_stderr}", off_out.status);
    let off_line = off_stderr
        .lines()
        .find(|line| line.starts_with("lsc borrow-fields: "))
        .unwrap_or_else(|| panic!("{source}: no `lsc borrow-fields:` line (off)\n{off_stderr}"));
    assert!(
        off_line.contains(" 2 counted, 2 borrowed,") && off_line.ends_with(", 0 written in scope"),
        "{source} (LSC_BORROW_FIELDS_INTRA_FILE=off): expected both field reads borrowed, got `{off_line}`"
    );
    let ran_off = run(&off_bin);
    assert!(
        ran_off.status.success() && String::from_utf8_lossy(&ran_off.stdout) == expected,
        "{source} (off, --checked-heap): {:?}\nstdout:\n{}\nstderr:\n{}",
        ran_off.status,
        String::from_utf8_lossy(&ran_off.stdout),
        String::from_utf8_lossy(&ran_off.stderr)
    );
}
