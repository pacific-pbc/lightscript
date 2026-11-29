//! lsc/bigint (lib/bigint; docs/l8-tls.md, "Part 6a"), the integers of any
//! size that lsc/tls checks RSA signatures on. Each program runs natively
//! and on node, plain and under tests/golden_node.rs's poisoned prelude:
//!
//! 1. tests/l8_bigint/cases.txt, 1,357 cases with Python's answers
//!    (tests/l8_bigint/README.md says how they were written): sums, products, Knuth's division with the
//!    rare refine and add-back steps, modular powers up to RSA-4096's size,
//!    decimal text, shifts, bytes and ints;
//! 2. the package's own cases, lib/bigint/tests, at each method's edges;
//! 3. lsc2 builds the cases program too, and on x86_64 Linux, where its
//!    programs run, the build prints the same;
//! 4. an ignored test that times RSA-4096's public operation, as
//!    docs/l8-tls.md records it.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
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

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A package hash covers nested test files, so each test package is copied
/// out of its library, its relative dependency paths are pointed at the
/// libraries, and it is locked there, as tests/l8_tls.rs does.
fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-bigint")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root().join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// The node build of the package in `directory`, at `program.mjs`.
fn node_build(directory: &Path) -> PathBuf {
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    script
}

/// Runs the package in `directory` natively, then builds it for node and
/// runs it plain and poisoned. Every run must succeed, and node's standard
/// output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "."]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = node_build(directory);
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

const MANIFEST: &str = "Package(
  name: \"lsc/bigint_cases\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"bigint\", path: \"../bigint\")]
)
";

/// A package whose program, tests/l8_bigint/cases.lsc, answers each line
/// of cases.txt, and that file's text, which it must print.
fn cases_workspace(name: &str) -> (PathBuf, String) {
    let cases = std::fs::read_to_string(root().join("tests/l8_bigint/cases.txt")).unwrap();
    assert_eq!(cases.lines().count(), 1357);
    assert!(!cases.contains(['"', '\\', '$']), "cases.txt needs no escape in a string literal");
    let program = include_str!("l8_bigint/cases.lsc");
    let placeholder = "\"@CASES@\"";
    assert_eq!(program.matches(placeholder).count(), 1);
    let lines: Vec<&str> = cases.lines().collect();
    let source = program.replace(placeholder, &format!("\"{}\"", lines.join("\\n")));
    (workspace(name, MANIFEST, &source, &[("../bigint", "lib/bigint")]), cases)
}

/// `got` is `want`, line for line, or the first lines that differ.
fn same_lines(got: &str, want: &str) {
    let wrong: Vec<String> = got
        .lines()
        .zip(want.lines())
        .filter(|(got, want)| got != want)
        .take(10)
        .map(|(got, want)| format!("got  {got}\nwant {want}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(got.lines().count(), want.lines().count(), "the number of lines");
}

/// Each line of cases.txt comes back with the same answer.
#[test]
fn python_cases_on_native_and_node() {
    let (directory, cases) = cases_workspace("cases");
    same_lines(&same_on_native_and_node(&directory), &cases);
}

/// lsc2 builds the cases program, a package with lib/bigint as a
/// dependency, as `lsc build` does. Its programs run on x86_64 Linux,
/// where the build must print cases.txt too.
#[test]
fn lsc2_builds_the_cases_program() {
    let (directory, cases) = cases_workspace("lsc2-cases");
    let out = directory.join("cases-lsc2");
    let built =
        Command::new(shared_lsc2::lsc2()).current_dir(root()).arg(&directory).arg("-o").arg(&out).output();
    succeeded(built.unwrap());
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        same_lines(&succeeded(Command::new(&out).output().unwrap()), &cases);
    } else {
        eprintln!("not running lsc2's build: its programs run on x86_64 Linux");
    }
}

/// lib/bigint/tests: each method at its edges, and each error.
#[test]
fn package_cases_on_native_and_node() {
    let directory = workspace(
        "package",
        include_str!("../lib/bigint/tests/package.lsc"),
        include_str!("../lib/bigint/tests/main.lsc"),
        &[("..", "lib/bigint")],
    );
    assert_eq!(same_on_native_and_node(&directory), "bigint cases passed\n");
}

/// The time of RSA-4096's public operation, s^65537 mod n, natively and on
/// node: run with `--ignored --nocapture`. docs/l8-tls.md records it.
#[test]
#[ignore]
fn rsa_4096_timing() {
    let source = include_str!("l8_bigint/rsa4096.lsc");
    let manifest = MANIFEST.replace("capabilities: [log]", "capabilities: [log, args]");
    let directory = workspace("rsa4096", &manifest, source, &[("../bigint", "lib/bigint")]);
    let binary = directory.join("rsa4096");
    succeeded(invoke(&directory, &["build", ".", "-o", binary.to_str().unwrap()]));
    let runs = 2000;
    let start = Instant::now();
    let out = succeeded(Command::new(&binary).arg(runs.to_string()).output().unwrap());
    assert_eq!(out, "true\n");
    let native = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
    eprintln!("native: {native:.3} ms per RSA-4096 public operation ({runs} runs)");
    if node_available() {
        let script = node_build(&directory);
        let runs = 20;
        let start = Instant::now();
        let out = succeeded(Command::new("node").arg(&script).arg(runs.to_string()).output().unwrap());
        assert_eq!(out, "true\n");
        let node = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        eprintln!("node: {node:.1} ms per RSA-4096 public operation ({runs} runs)");
    }
}
