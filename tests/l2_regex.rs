//! The pure LightScript regex package, exercised through the package-aware CLI.
//! Each run of a test program is bounded by its CPU time, not the clock
//! (tests/cpu_limit/mod.rs, `run_timed`): on a loaded hv host, node took
//! 19.8 s by the clock for a pattern that takes 1 to 1.6 s (#815).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// The CPU time, user plus system, that one run of the cases program may
/// take, built: native, node, and node under the poisoned prelude. On a
/// quiet CI host (Nov 6) the node runs took 4.1 and 5.2 s. A pattern that
/// took a backtracking engine exponential time on `compile`, or that the
/// step budget did not stop on `compileBacktracking`, would not end; the
/// kernel stops a run one second past this (`RLIMIT_CPU`).
const CASES_LIMIT: Duration = Duration::from_secs(20);

/// The same for one run of the memory program, native or node: 2.7 s of
/// CPU time on node on a quiet CI host (Nov 6).
const MEMORY_LIMIT: Duration = Duration::from_secs(30);

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

/// Builds the package in `directory` natively, then runs it within
/// `CASES_LIMIT` of CPU time, and gives what it prints.
fn native_cases(directory: &Path) -> String {
    let program = directory.join("cases");
    succeeded(invoke(directory, &["build", "--dev", ".", "-o", program.to_str().unwrap()]));
    let (output, time) = cpu_timed(Command::new(&program), CASES_LIMIT);
    eprintln!("native: {time:?} of CPU time");
    succeeded(output)
}

/// Runs `command` to its end within `limit` of CPU time, and gives its
/// output and the CPU time it took.
fn cpu_timed(mut command: Command, limit: Duration) -> (Output, Duration) {
    command.stdin(Stdio::null());
    cpu_limit::run_timed(&mut command, limit).unwrap_or_else(|e| panic!("{command:?}: {e}"))
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// A package hash covers nested test files, so the test package is copied out
/// of `lib/regex` and locked there against the library (docs/l1-json.md,
/// "Language gaps" item 9).
fn workspace(name: &str, manifest: &str, source: &str, relative_dependency: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l2-regex")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/regex");
    let manifest = manifest
        .replace(&format!("path: \"{relative_dependency}\""), &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// How many `pattern: N ms` entries follow `prefix`, each in whole
/// milliseconds by the program's clock. They are printed, not bounded: a
/// loaded box slows the clock, so the bound is on the run's CPU time.
fn timed_entries(line: &str, prefix: &str) -> usize {
    let entries = line.strip_prefix(prefix).unwrap();
    let mut timed = 0;
    for entry in entries.split("; ") {
        let (pattern, time) = entry.rsplit_once(": ").unwrap();
        let ms = time.strip_suffix(" ms").map(str::parse::<u64>);
        assert!(matches!(ms, Some(Ok(_))), "{pattern}: {time}");
        timed += 1;
    }
    timed
}

/// Every case table in lib/regex/tests/main.lsc, then the patterns that take
/// a backtracking engine exponential time: on `compile` they must finish,
/// and on `compileBacktracking` they must stop with the step-budget error.
/// Each takes under 0.1 s natively on a quiet box. The run must end within
/// `CASES_LIMIT` of CPU time, and the times are printed.
#[test]
fn syntax_matching_errors_and_pathological_patterns() {
    let directory = workspace(
        "cases",
        include_str!("../lib/regex/tests/package.lsc"),
        include_str!("../lib/regex/tests/main.lsc"),
        "..",
    );
    let output = native_cases(&directory);
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 5, "{output}");
    assert_eq!(lines[0], "regex cases passed: 403", "{output}");
    assert_eq!(timed_entries(lines[2], "pathological: "), 6, "{output}");
    assert_eq!(timed_entries(lines[3], "budget: "), 5, "{output}");
    eprintln!("{}\n{}\n{}", lines[2], lines[3], lines[4]);
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as `tests/node_packages.rs` does.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// The same program on node:
/// `lsc build --target node --main`, run plain and under the poisoned
/// prelude. Each run must pass what the native run above passes, under the
/// same checks: the same first two lines as native (every case, and each
/// table's count), and the same pathological and budget patterns, each run
/// within the same `CASES_LIMIT` of CPU time.
#[test]
fn the_same_cases_pass_on_node() {
    let directory = workspace(
        "node",
        include_str!("../lib/regex/tests/package.lsc"),
        include_str!("../lib/regex/tests/main.lsc"),
        "..",
    );
    let native = native_cases(&directory);
    let native: Vec<_> = native.lines().collect();
    assert_eq!(native.len(), 5, "native: {native:?}");
    assert_eq!(native[0], "regex cases passed: 403", "native: {native:?}");
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let script = directory.join("cases.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let mut node = Command::new("node");
        node.arg(&script);
        let (output, time) = cpu_timed(node, CASES_LIMIT);
        let output = succeeded(output);
        let lines: Vec<_> = output.lines().collect();
        let label = script.display();
        eprintln!("{label}: {time:?} of CPU time");
        assert_eq!(lines.len(), 5, "{label}: {output}");
        assert_eq!(lines[..2], native[..2], "{label}: {output}");
        assert_eq!(timed_entries(lines[2], "pathological: "), 6, "{label}: {output}");
        assert_eq!(timed_entries(lines[3], "budget: "), 5, "{label}: {output}");
        assert!(lines[4].starts_with("throughput: findAll "), "{label}: {output}");
        eprintln!("{label}:\n{}\n{}\n{}", lines[2], lines[3], lines[4]);
    }
}

/// Matches two patterns against "" (see the test below), and prints the
/// milliseconds each search took.
const MEMORY_PROGRAM: &str = r#"import regex

error struct TestFailure:
  message: str

fn repeated(unit: str, count: int) -> str:
  let out = ""
  let i = 0
  while i < count:
    now out = out + unit
    now i = i.add(1, saturate)
  out

// The match and the last group must be empty, at 0.
fn emptyMatch[clock](label: str, pattern: str) -> str | TestFailure | regex.RegexError:
  compiled = regex.compile(pattern)!
  last = compiled.groupCount()
  started = clock.nowMs()
  found = compiled.find("")
  elapsed = clock.nowMs().sub(started, saturate)
  from = found?.start() ?: -1
  to = found?.end() ?: -1
  group = found?.group(last) ?: "<nil>"
  if from != 0 or to != 0 or group != "":
    return TestFailure(message: label + ": " + from.text() + "-" + to.text() + " [" + group + "]")
  label + ": " + elapsed.text() + " ms"

fn main[log, clock]() -> null | TestFailure | regex.RegexError:
  saves = emptyMatch("1000 groups repeated 24 times", "(?:" + repeated("()", 1000) + "){24}")!
  splits = emptyMatch("8000 groups then 8000 splits", repeated("()", 8000) + "(?:(?:()|){1000}){8}")!
  print("memory cases passed: 2")
  print("memory: " + saves + "; " + splits)
  null
"#;

fn memory_lines(label: &str, output: &str) {
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 2, "{label}: {output}");
    assert_eq!(lines[0], "memory cases passed: 2", "{label}: {output}");
    assert_eq!(timed_entries(lines[1], "memory: "), 2, "{label}: {output}");
    eprintln!("{label}: {}", lines[1]);
}

/// The Pike VM's memory grows with the program, not with the saves times
/// the capture slots. Each pattern compiles to 48,001 instructions with one
/// character test, and matches "" at 0:
/// 1. `(?:` + 1000 x `()` + `){24}`: 48,000 saves in a row, and 2,002
///    slots. A VM that copies the slots at each save holds about 96 million
///    offsets.
/// 2. 8000 x `()` + `(?:(?:()|){1000}){8}`: 8000 splits, each followed by a
///    save, and 16,004 slots. A VM that keeps a copy of the slots for each
///    pending split, as an earlier VM did, holds about 128
///    million offsets.
///
/// The native program runs with a 64 MB budget (`--memory 64_mib`), and node
/// under `--max-old-space-size=64`. Either stops a run that needs hundreds
/// of megabytes: native with SIGKILL, node with a fatal heap error.
#[test]
fn memory_grows_with_the_program_not_with_saves_times_slots() {
    let directory = workspace("memory", include_str!("../lib/regex/tests/package.lsc"), MEMORY_PROGRAM, "..");
    let program = directory.join("memory");
    succeeded(invoke(
        &directory,
        &["build", "--dev", ".", "-o", program.to_str().unwrap(), "--memory", "64_mib"],
    ));
    let native = cpu_timed(Command::new(&program), MEMORY_LIMIT);
    let node = node_available().then(|| {
        let script = directory.join("memory.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        let mut node = Command::new("node");
        node.arg("--max-old-space-size=64").arg(&script);
        cpu_timed(node, MEMORY_LIMIT)
    });
    eprintln!(
        "native: {:?}, {:?} of CPU time; node: {:?}",
        native.0.status,
        native.1,
        node.as_ref().map(|(output, time)| (output.status, time))
    );
    memory_lines("native", &succeeded(native.0));
    match node {
        Some((node, _)) => memory_lines("node", &succeeded(node)),
        None => eprintln!("skipped the node run: `node` is not on PATH"),
    }
}
