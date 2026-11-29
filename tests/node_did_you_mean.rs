//! Did-you-mean (stdlib S2-19) on the node target: each tests/help/typo-*
//! program, a misspelt method, field, name, function, type, operation,
//! capability, module item or label, fails `lsc check --target node` with
//! the same error and help lines as the native check that
//! tests/help_lines.rs runs, and its `.fixed.lsc` twin, which writes the
//! name the help line guesses, runs on node and prints its `// expect:`
//! lines. Off CI the runs skip when `node` is not on PATH.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str], path: &Path) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .arg(path)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn typos() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            name.starts_with("typo-") && name.ends_with(".lsc") && !name.ends_with(".fixed.lsc")
        })
        .collect();
    files.sort();
    assert!(files.len() >= 15, "{files:?}");
    files
}

#[test]
fn a_typo_reads_the_same_on_node() {
    let mut failures = Vec::new();
    for path in typos() {
        let native = lsc(&["check", "--dev"], &path);
        let node = lsc(&["check", "--dev", "--target", "node"], &path);
        let stderr = text(&node.stderr);
        if native.status.success() || node.status.success() || node.stderr != native.stderr {
            failures.push(format!(
                "{}: native printed\n{}\nnode printed\n{stderr}",
                path.display(),
                text(&native.stderr)
            ));
        }
        // A guess is on its own help line or in the error message.
        let source = std::fs::read_to_string(&path).unwrap();
        let help: Vec<&str> = source.lines().filter_map(|l| comments::directive(l, " help: ")).collect();
        let printed: Vec<&str> = stderr.lines().filter_map(|l| l.strip_prefix("  help: ")).collect();
        if help != ["none"] && printed != help {
            failures.push(format!("{}: node printed help {printed:#?}, not {help:#?}", path.display()));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn each_typo_s_fix_runs_on_node() {
    if !node_available() {
        return;
    }
    let mut failures = Vec::new();
    for path in typos() {
        let fixed = path.with_extension("fixed.lsc");
        let source = std::fs::read_to_string(&fixed).unwrap();
        let expected: Vec<&str> =
            source.lines().filter_map(|l| comments::directive(l, " expect: ")).collect();
        let run = lsc(&["run", "--dev", "--target", "node"], &fixed);
        let stdout = text(&run.stdout);
        if !run.status.success() || stdout.lines().collect::<Vec<_>>() != expected {
            failures.push(format!(
                "{} on node: expected {expected:?}, got {:?}, stdout {stdout:?}, stderr:\n{}",
                fixed.display(),
                run.status.code(),
                text(&run.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
