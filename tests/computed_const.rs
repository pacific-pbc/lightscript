//! Computed constants, on by default since U4: `const name: T = value` is
//! worked out at its first read, and `--unstable-computed-const` is
//! refused. Each read calls a hidden
//! function. On node (U2) and natively (U3a) it keeps the value of the
//! first read, natively with its buffers static (U3b).
//!
//! The programs are in tests/computed_const/:
//!
//! 1. A program with `// error:` lines fails `lsc check --dev` with one
//!    error line per `// error:` line, in order, each holding its message,
//!    and prints each of its `// help:` lines as a `  help: ` line. Each of the ten rules has one, with rules 4, 8 and
//!    9 through a helper, a closure written in a helper and an interface
//!    method, and rule 8 has one for each member of its marked set:
//!    `tryPush`, `tryConcat`, `Bytes.tryWithCapacity` and `e.trace()`.
//! 2. A program with `// expect:` lines, built with `lsc build --dev`
//!    natively and for node, prints them. Each
//!    builds from tests/computed_const/ by its file name, so a trace's place
//!    is `function (<file>.lsc:<line>)`.
//! 3. U2: on node, each constant of `once.lsc` is worked out once
//!    (`node_works_out_each_constant_once`), and `kept-copies.lsc` changes
//!    copies of reads in each place the JS generators keep a value
//!    uncopied when it is fresh, leaving the constant as it was.
//! 4. U3a: natively, each constant is worked out once
//!    (`native_works_out_each_constant_once`, with native/kept-once.lsc,
//!    which runs natively only); 48 tasks that read a constant first at once
//!    get equal values, and 48 that change copies of reads at once leave it
//!    as it was (`first-reads.lsc`); and `kept-shapes.lsc` changes a copy of
//!    a read of each shape in each place that holds one
//!    (compiler/lsc/lower_constants.lsc, "The hazard").
//! 5. U3b: natively, the kept value's buffers are static, deep.
//!    `static-shapes.lsc` changes a copy of a read of each shape
//!    `kept-shapes.lsc` leaves out (Bytes, a Set, a Map of lists, a struct
//!    of a tuple and a list of structs, a list that holds one list twice, a
//!    constant built from another), and `native_keeps_static_blocks` reads
//!    a kept value between rounds of churn under `--memory`
//!    (native/kept-static.lsc). The Rust lsc's unit tests in
//!    src/codegen/kept_tests.rs checked the mark's place in the read, and
//!    src/heap_runtime_tests.rs `lsc.mark_static`; they went with its
//!    sources (14f0e75ac9), and nothing checks either apart from these runs
//!    (lsc marks a kept buffer in compiler/lsc/lower_constants.lsc,
//!    `markStatic`).
//!
//! lsc's half of U1 (compiler/lsc) runs these with `LSC_TEST_COMPILER`
//! set to its `lsc`, and must give the same text. What lsc2 matches, as the
//! Rust lsc does it:
//!
//! 1. The parser takes `const name: T = value`. In
//!    `lsc ast`, the `const` node holds its `doc` line, then the `type`
//!    node, then the value (tests/ast/computed.lsc).
//! 2. Since U4 every link takes computed constants, and the flag is
//!    refused (`the_flag_is_refused_now_that_they_are_on`).
//! 3. The value is the body of a function with no parameters
//!    and no capabilities that returns `T`. Its name, `<name>$const`, never
//!    shows: messages and trace places say `<name>`. A read is a call of
//!    it; a range bound, a parameter's or
//!    field's default and a change refuse it in the linker. Rules 2 and 3
//!    come before any body is checked, rules 4, 8 and 9 after every body,
//!    at the constant's `const`, nearest function first.
//! 4. A `const` without a type whose value is not known when the program
//!    builds keeps its error, with the help line `untyped-help.lsc` names,
//!    with a literal `T`.
//! 5. `lsc test` takes computed constants in each test it builds.

mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// The flag that turned computed constants on before U4, now refused.
const FLAG: &str = "--unstable-computed-const";

/// A program that exits 0 only when its first argument is `FLAG`.
const WORDS: &str = concat!(
    "fn main[args]() -> int in 0..255:\n",
    "  if (args.list().get(0) ?: \"\") == \"--unstable-computed-const\": return 0\n",
    "  1\n",
);

/// How much CPU time one compile or run may take.
const LIMIT: Duration = Duration::from_secs(60);

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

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

/// Every program is an error program or a golden one, never both.
#[test]
fn each_program_says_what_it_tests() {
    for (name, source) in programs() {
        let errors = directive(&source, "error").len();
        let expects = directive(&source, "expect").len();
        assert!((errors == 0) != (expects == 0), "{name}: `// error:` lines or `// expect:` lines, one kind");
    }
}

/// Part 1 of the module comment: each error program fails with its errors and
/// help lines.
#[test]
fn errors_report_expected_messages() {
    let mut failures = Vec::new();
    for (name, source) in programs() {
        let expected = directive(&source, "error");
        if expected.is_empty() {
            continue;
        }
        let mut check = lsc();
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

/// Builds `name` from tests/computed_const/ with `args`, and
/// runs the result with `runner` (none: the build itself), comparing its
/// standard output with the program's `// expect:` lines.
fn expect_output(
    name: &str,
    source: &str,
    build: &[&str],
    out: &Path,
    runner: Option<&str>,
) -> Option<String> {
    let built =
        within_limit(lsc().current_dir(dir()).arg("build").args(build).arg(name).arg("-o").arg(out), name);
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

/// Part 2 of the module comment, natively.
#[test]
fn programs_print_expected_output() {
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("computed_const");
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

/// Part 2 of the module comment, on node.
#[test]
fn programs_print_expected_output_on_node() {
    if !node_available() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("computed_const_node");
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

/// U2: on node, each computed constant's value runs once, at its first
/// read. `once.lsc` reads `names` six times, once in `shout`'s value. The
/// test adds a line to the function that holds each value (src/jsgen.rs,
/// `write_kept`) that writes to standard error, and counts those lines.
#[test]
fn node_works_out_each_constant_once() {
    if !node_available() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let script = fresh("once").join("once.mjs");
    let built = within_limit(
        lsc()
            .current_dir(dir())
            .arg("build")
            .args(["--dev", "--target", "node", "--main", "once.lsc", "-o"])
            .arg(&script),
        "once.lsc",
    );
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

/// U3a: natively, each computed constant's value runs once, at its first
/// read (compiler/lsc/lower_constants.lsc). native/kept-once.lsc holds 64 more reads of a
/// 4 MiB constant and prints whether `mem.taken()` grew by less than the
/// value's 4 MiB. It builds once under a `--memory` budget, which counts
/// each block exactly, so even one more run of the value shows, and once
/// with the growable heap, which maps memory in pieces of at least 64 MiB,
/// so 64 more runs (256 MiB) show. Of the ways to see a second run,
/// this is the one a program itself has: the rules leave a value nothing
/// else that tells runs apart, a dev-only probe would be code only tests
/// run, and the emitted IR shows the code but not what it does. The
/// program is not a golden one: node copies each read it stores (U2), so
/// its heap grows there, and `node_works_out_each_constant_once` counts
/// node's runs.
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

/// U3b: natively, a kept value's buffers are static arena blocks, never
/// freed or given out again (runtime/heap.lsc, `markStatic`).
/// native/kept-static.lsc reads a kept value 10,000 times between rounds
/// of churn and prints whether each run of reads left `mem.taken()` where
/// it was, and whether the value still holds what its first read held. It
/// builds under a `--memory` budget, which counts each block exactly and
/// places blocks first fit, and with the growable heap. It runs natively
/// only: on node, `mem.taken()` follows the JavaScript heap.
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

/// Unit U4: computed constants are
/// on by default, so the flag is refused for every command but `server`,
/// `ir` and `json`, before or
/// after the command's word, but not
/// after `lsc run`'s first source, where words are the program's own.
#[test]
fn the_flag_is_refused_now_that_they_are_on() {
    let list = dir().join("list.lsc");
    for words in [vec!["check", FLAG], vec!["fmt", FLAG], vec![FLAG, "build"], vec!["run", FLAG]] {
        let out = within_limit(lsc().args(&words).arg(&list), "flag");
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
fn the_flag_after_run_s_source_is_the_program_s() {
    let tree = fresh("passthrough");
    std::fs::write(tree.join("words.lsc"), WORDS).unwrap();
    let out = within_limit(lsc().current_dir(&tree).args(["run", "words.lsc", FLAG]), "run words");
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
        .join(format!("computed_const_{name}_{}_{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `lsc test` builds each test with computed constants, with no flag.
#[test]
fn lsc_test_takes_computed_constants() {
    let tree = fresh("test");
    std::fs::write(
        tree.join("test_kept.lsc"),
        "const sizes: List<int> = [1, 2]\n\nfn main() -> int in 0..255:\n  if sizes.length() == 2: return 0\n  1\n",
    )
    .unwrap();
    let out = within_limit(lsc().current_dir(&tree).arg("test").arg("."), "lsc test");
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
