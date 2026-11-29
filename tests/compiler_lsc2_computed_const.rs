//! Computed constants (compute-once; on by default), in lsc2 (compiler/lsc2): the programs of
//! tests/computed_const/, which tests/computed_const.rs runs with the lsc
//! under test, run with the shared lsc2 and give the text they expect.
//!
//! 1. A program with `// error:` lines fails `lsc2 check --dev` with one
//!    error line per `// error:` line, in order, each holding its message,
//!    and prints each of its `// help:` lines as a `  help: ` line.
//! 2. A program with `// expect:` lines, built with `lsc2 build --dev`
//!    natively and for node, prints them.
//! 3. `lsc2 run` and `lsc2 test` take computed constants with no flag, and
//!    every command refuses `--unstable-computed-const` (driver.lsc,
//!    `computedConstRefusal`).
//! 4. On node, each constant of `once.lsc` is worked out once
//!    (`node_works_out_each_constant_once`).
//! 5. Natively, each constant is worked out once
//!    (`native_works_out_each_constant_once`, with native/kept-once.lsc,
//!    which runs natively only), and part 2's `first-reads.lsc` and
//!    `kept-shapes.lsc` check 48 tasks that read a constant first at once
//!    and copies of reads changed in each place that holds one
//!    (compiler/lsc2/lower_constants.lsc).
//!    `kept-words.lsc` reads constants whose slot holds no buffer: an
//!    `int`, a `float64`, a `bool` and a struct of words.
//! 6. Natively, the kept value's buffers are static, deep
//!    (lower_constants.lsc, `lowerStaticMark`). Part 2's
//!    `static-shapes.lsc` changes a copy of a read of each shape that
//!    `kept-shapes.lsc` leaves out, and `native_keeps_static_blocks` reads
//!    a kept value between rounds of churn (native/kept-static.lsc).
//!
//! Every link takes computed constants (modules.lsc, `computedConsts`).

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc2::cpu_limit;
use shared_lsc2::lsc2;

/// The flag that turned computed constants on before they were on by default, now refused.
const FLAG: &str = "--unstable-computed-const";

/// A program that exits 0 only when its first argument is `FLAG`.
const WORDS: &str = concat!(
    "fn main[args]() -> int in 0..255:\n",
    "  if (args.list().get(0) ?: \"\") == \"--unstable-computed-const\": return 0\n",
    "  1\n",
);

/// How much CPU time one compile or run may take: well over
/// `cpu_limit::LOADED_SMT_FACTOR` times `QUIET_LARGEST`
/// (`the_limit_leaves_room_on_a_loaded_smt_host`). It still stops a
/// compile that spins without end.
const LIMIT: Duration = Duration::from_secs(120);

/// The CPU time that the costliest compile here took alone, with no
/// cache, as cargo's `CARGO_PKG_NAME=lsc` gives it:
/// `lsc2 build --unstable-computed-const --dev regex.lsc`, 2.1 s; every
/// other 1.6 s or less. On a CI host (Intel Xeon Platinum 8375C, 32 cores, 64 threads) in a
/// 16-CPU scope at host loads of 0.3 to 1.3, Nov 12 2026, main da872373,
/// one test at a time with 2 CPU workers, as a CI test thread's share
/// gives (tests/support/pick_jobs.rs).
const QUIET_LARGEST: Duration = Duration::from_secs(3);

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/computed_const")
}

/// Runs `cmd` within `LIMIT`.
fn within_limit(cmd: &mut Command, what: &str) -> Output {
    cpu_limit::run(cmd, LIMIT).unwrap_or_else(|error| panic!("{what}: {error}"))
}

/// Each program in tests/computed_const/ (not the modules it imports), by
/// file name, with its source, sorted.
fn programs() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "lsc"))
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no programs in {}", dir().display());
    found
}

/// The text after each `// <key>:` line of `source`.
fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}:");
    source
        .lines()
        .filter_map(|l| comments::directive(l, &key))
        .map(|rest| rest.trim_start().to_string())
        .collect()
}

/// The programs with `// expect:` lines.
fn goldens() -> Vec<(String, String)> {
    programs().into_iter().filter(|(_, source)| !directive(source, "expect").is_empty()).collect()
}

/// Part 1 of the opening comment's list.
#[test]
fn errors_report_expected_messages() {
    let mut failures = Vec::new();
    for (name, source) in programs() {
        let expected = directive(&source, "error");
        if expected.is_empty() {
            continue;
        }
        let mut check = Command::new(lsc2());
        check.current_dir(dir()).arg("check");
        let out = within_limit(check.arg("--dev").arg(&name), &name);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let errors: Vec<&str> = stderr.lines().filter(|line| line.contains(": error: ")).collect();
        let matched = errors.len() == expected.len()
            && errors.iter().zip(&expected).all(|(line, want)| line.contains(want.as_str()));
        let helps_missing: Vec<String> = directive(&source, "help")
            .into_iter()
            .filter(|help| !stderr.lines().any(|line| line == format!("  help: {help}")))
            .collect();
        if out.status.success() || !matched || !helps_missing.is_empty() {
            failures.push(format!(
                "{name}: expected errors {expected:?} and help lines {helps_missing:?}, got status {:?}, stderr:\n{stderr}",
                out.status.code()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Builds `name` from tests/computed_const/ with `build`, and
/// runs the result with `runner` (none: the build itself), comparing its
/// standard output with the program's `// expect:` lines.
fn expect_output(
    name: &str,
    source: &str,
    build: &[&str],
    out: &Path,
    runner: Option<&str>,
) -> Option<String> {
    let mut command = Command::new(lsc2());
    command.current_dir(dir()).arg("build").args(build).arg(name).arg("-o").arg(out);
    let built = within_limit(&mut command, name);
    if !built.status.success() {
        return Some(format!("{name}: build failed:\n{}", String::from_utf8_lossy(&built.stderr)));
    }
    let mut run = match runner {
        Some(runner) => {
            let mut command = Command::new(runner);
            command.arg(out);
            command
        }
        None => Command::new(out),
    };
    let ran = within_limit(run.stdin(Stdio::null()), name);
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let actual: Vec<&str> = stdout.lines().collect();
    let expected = directive(source, "expect");
    if actual != expected || !ran.status.success() {
        return Some(format!(
            "{name}: expected {expected:?}, got {actual:?} ({})\nstderr: {}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr)
        ));
    }
    None
}

/// Part 2 of the opening comment's list, natively.
#[test]
fn programs_print_expected_output() {
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc2_computed_const");
    std::fs::create_dir_all(&out_dir).unwrap();
    let failures: Vec<String> = goldens()
        .iter()
        .filter_map(|(name, source)| {
            let exe = out_dir.join(Path::new(name).file_stem().unwrap());
            expect_output(name, source, &["--dev"], &exe, None)
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Whether `node` answers. Off CI its absence skips the node runs; on CI
/// (`CI` set) it fails, as in tests/golden_node.rs.
fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// Part 2 of the opening comment's list, on node.
#[test]
fn programs_print_expected_output_on_node() {
    if !node_available() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc2_computed_const_node");
    std::fs::create_dir_all(&out_dir).unwrap();
    let failures: Vec<String> = goldens()
        .iter()
        .filter_map(|(name, source)| {
            let script = out_dir.join(Path::new(name).file_stem().unwrap()).with_extension("mjs");
            expect_output(name, source, &["--dev", "--target", "node", "--main"], &script, Some("node"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The constants of `once.lsc`, each read more than once.
const ONCE: [&str; 2] = ["names", "shout"];

/// Part 4: on node, each computed constant's value runs once, at its first
/// read (js_gen.lsc, `jsKept`), as tests/computed_const.rs's test of
/// the same name checks for the lsc under test. The test adds a line to the
/// function that holds each value that writes to standard error, and
/// counts those lines.
#[test]
fn node_works_out_each_constant_once() {
    if !node_available() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let script = fresh("once").join("once.mjs");
    let mut command = Command::new(lsc2());
    command.current_dir(dir()).arg("build");
    command.args(["--dev", "--target", "node", "--main", "once.lsc", "-o"]).arg(&script);
    let built = within_limit(&mut command, "once.lsc");
    assert!(built.status.success(), "build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let mut js = std::fs::read_to_string(&script).unwrap();
    for constant in ONCE {
        let end = format!("{constant}_u24_const$value() {{");
        let lines: Vec<String> = js
            .lines()
            .filter(|l| l.starts_with("function ") && l.ends_with(&end))
            .map(String::from)
            .collect();
        assert_eq!(lines.len(), 1, "one function holds `{constant}`'s value, got {lines:?}");
        let counted = format!("{}\n  console.error(\"computed {constant}\");", lines[0]);
        js = js.replacen(&lines[0], &counted, 1);
    }
    std::fs::write(&script, &js).unwrap();
    let ran = within_limit(Command::new("node").arg(&script).stdin(Stdio::null()), "once.mjs");
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "node failed ({}):\n{stderr}", ran.status);
    for constant in ONCE {
        let runs = stderr.lines().filter(|l| *l == format!("computed {constant}")).count();
        assert_eq!(runs, 1, "`{constant}`'s value ran {runs} times:\n{stderr}");
    }
}

/// Part 5: natively, each computed constant's value runs once, at its
/// first read (compiler/lsc2/lower_constants.lsc), as tests/computed_const.rs's
/// test of the same name checks for the lsc under test. native/kept-once.lsc holds
/// 64 more reads of a 4 MiB constant and prints whether `mem.taken()` grew
/// by less than the value's 4 MiB, which even one more run of the value
/// cannot do. It builds once with lsc2's own heap and once under a
/// `--memory` budget, which must hold the kept value.
#[test]
fn native_works_out_each_constant_once() {
    let name = "native/kept-once.lsc";
    let source = std::fs::read_to_string(dir().join(name)).unwrap();
    let out_dir = fresh("kept_once");
    let failures: Vec<String> = [&["--dev"][..], &["--dev", "--memory", "512_mib"][..]]
        .iter()
        .enumerate()
        .filter_map(|(index, build)| {
            expect_output(name, &source, build, &out_dir.join(format!("kept-once-{index}")), None)
                .map(|failure| format!("{build:?}: {failure}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Part 6: natively, a kept value's buffers are static, never freed or
/// given out again (compiler/lsc2/lower_constants.lsc, `lowerStaticMark`),
/// as tests/computed_const.rs's test of the same name checks for the lsc
/// under test. native/kept-static.lsc reads a kept value 10,000 times between
/// rounds of churn and prints whether each run of reads left `mem.taken()`
/// where it was, and whether the value still holds what its first read
/// held. It builds under a `--memory` budget and with lsc2's own heap.
#[test]
fn native_keeps_static_blocks() {
    let name = "native/kept-static.lsc";
    let source = std::fs::read_to_string(dir().join(name)).unwrap();
    let out_dir = fresh("kept_static");
    let failures: Vec<String> = [&["--dev", "--memory", "64_mib"][..], &["--dev"][..]]
        .iter()
        .enumerate()
        .filter_map(|(index, build)| {
            expect_output(name, &source, build, &out_dir.join(format!("kept-static-{index}")), None)
                .map(|failure| format!("{build:?}: {failure}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Part 3: `lsc2 run` takes computed constants with no flag.
#[test]
fn lsc2_run_takes_computed_constants() {
    let (name, source) = goldens().into_iter().find(|(name, _)| name == "list.lsc").expect("list.lsc");
    let ran = within_limit(Command::new(lsc2()).current_dir(dir()).arg("run").arg("--dev").arg(&name), "run");
    let printed = String::from_utf8_lossy(&ran.stdout);
    let expected = directive(&source, "expect");
    assert!(
        ran.status.success() && printed.lines().collect::<Vec<_>>() == expected,
        "{printed}\n{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// Part 3: every command refuses the flag, as lsc does.
#[test]
fn the_flag_is_refused_now_that_they_are_on() {
    let list = dir().join("list.lsc");
    for words in [vec!["check", FLAG], vec!["fmt", FLAG], vec!["run", FLAG]] {
        let out = within_limit(Command::new(lsc2()).args(&words).arg(&list), "flag");
        assert!(!out.status.success(), "{words:?} passed");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("computed constants are on by default: drop `--unstable-computed-const`"),
            "{words:?}: {stderr}"
        );
    }
}

/// Part 3: after `run`'s first source the flag is the program's own word,
/// which it receives, never refused.
#[test]
fn lsc2_run_passes_the_flag_after_the_source_on() {
    let tree = fresh("passthrough");
    std::fs::write(tree.join("words.lsc"), WORDS).unwrap();
    let out = within_limit(
        Command::new(lsc2()).current_dir(&tree).args(["run", "words.lsc", FLAG]),
        "lsc2 run words",
    );
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A new, empty folder under the test's own temporary folder.
fn fresh(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("lsc2_computed_const_{name}_{}_{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Part 3: `lsc2 test` builds each test with computed constants, with no
/// flag.
#[test]
fn lsc2_test_takes_computed_constants() {
    let tree = fresh("test");
    std::fs::write(
        tree.join("test_kept.lsc"),
        "const sizes: List<int> = [1, 2]\n\nfn main() -> int in 0..255:\n  if sizes.length() == 2: return 0\n  1\n",
    )
    .unwrap();
    let out = within_limit(Command::new(lsc2()).current_dir(&tree).arg("test").arg("."), "lsc2 test");
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `LIMIT` leaves the costliest compiles room on a loaded CI host with two
/// threads per core (`cpu_limit::LOADED_SMT_FACTOR`), where a fixed limit
/// failed other suites' builds and checks (compiler_lsc2_gaps' and
/// compiler_lsc2_check_jobs' suites, Nov 11 2026).
#[test]
fn the_limit_leaves_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        LIMIT >= QUIET_LARGEST * factor,
        "LIMIT is {LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST:?} the costliest compile takes alone"
    );
}
