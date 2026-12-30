//! S1-17 on `--target node`: `env.cwd()`, `env.homeDir()`,
//! `env.tempDir()`, `env.configDir()`, `env.hostname()`, `env.platform`
//! and `env.machine` run the program tests/env_dirs.rs runs natively, in
//! the same environments, plainly and under `tests/golden_node.rs`'s
//! poisoned prelude, and print the same lines native does.
//!
//! The whole file skips cleanly when `node` is not on PATH, except on CI.

#[path = "support/ci.rs"]
mod ci;
mod env_dirs_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use env_dirs_common::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `node`'s path on PATH: the runs with no environment cannot look it up.
fn node() -> Option<PathBuf> {
    let found = std::env::var_os("PATH")
        .and_then(|path| std::env::split_paths(&path).map(|dir| dir.join("node")).find(|p| p.is_file()))
        .filter(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found.is_some() || !ci::on_ci(), "`node` is not on PATH, and `CI` or `LSC_CI_HOME` is set");
    if found.is_none() {
        eprintln!("skipping: node is not installed");
    }
    found
}

fn fresh(name: &str) -> PathBuf {
    fresh_in("node-env-dirs", name)
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as `tests/clock_mono.rs` does.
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

/// Builds `source` with `lsc build --dev --target node --main` into
/// `dir/main.mjs`.
fn build(dir: &Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let js = dir.join("main.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        js.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    js
}

/// Each fact, in each environment of `cases()`, as native gives it: the
/// variables' values trimmed of trailing slashes, an empty or overlong one
/// ignored, a relative `XDG_CONFIG_HOME` ignored, the account's home when
/// `HOME` is not set, and node's "x64" written "x86_64".
#[test]
fn host_facts_follow_the_environment_on_node() {
    let Some(node) = node() else { return };
    let dir = fresh("cases");
    let js = build(&dir, FACTS_PROGRAM);
    for script in [js.clone(), poisoned(&js)] {
        check_cases(&dir, false, || {
            let mut command = Command::new(&node);
            command.arg(&script);
            command
        });
    }
}

/// The command `lsc caps --target node` prints for `source` in `dir`, with
/// the real path of `script` for its placeholder, as the program and its
/// arguments.
fn caps_command(dir: &Path, source: &str, node: &Path, script: &Path) -> Command {
    let src = dir.join("caps.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["caps", src.to_str().unwrap(), "--target", "node"]);
    assert!(out.status.success(), "lsc caps: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("env: runs on node"), "{stdout}");
    let line =
        stdout.lines().find_map(|l| l.strip_prefix("node: node --permission ")).expect("the node command");
    let real = script.canonicalize().unwrap();
    let line = line.replace("<real path of program.mjs>", real.to_str().unwrap());
    let mut command = Command::new(node);
    command.arg("--permission").args(line.split_whitespace());
    command
}

/// The command `lsc caps --target node` prints runs the facts as plain
/// node does: node's permission model refuses `env.cwd()`'s chdir to ".",
/// and `process.cwd()` still gives the directory node started in.
#[test]
fn host_facts_run_under_the_caps_command() {
    let Some(node) = node() else { return };
    let dir = fresh("caps");
    let js = build(&dir, FACTS_PROGRAM);
    for script in [js.clone(), poisoned(&js)] {
        check_cases(&dir, false, || caps_command(&dir, FACTS_PROGRAM, &node, &script));
    }
}

/// A working directory of PATH_MAX - 1 bytes is its path, and one of
/// PATH_MAX + 1 bytes "I/O failed", as natively (tests/env_dirs.rs).
#[test]
fn the_working_directory_stops_at_path_max_on_node() {
    let Some(node) = node() else { return };
    let dir = fresh("path-max");
    let js = build(&dir, FACTS_PROGRAM);
    check_path_max(&dir, || {
        let mut command = Command::new(&node);
        command.arg(&js);
        command
    });
}

/// Node caches `process.cwd()`; `env.cwd()` drops the cache first, so a
/// directory removed while the program runs is "notFound", as natively,
/// not the path node remembers.
#[test]
fn a_directory_removed_while_running_is_not_found_on_node() {
    let Some(node) = node() else { return };
    let dir = fresh("removed");
    let js = build(&dir, REMOVED_PROGRAM);
    for script in [js.clone(), poisoned(&js)] {
        check_removed_while_running(&dir, || {
            let mut command = Command::new(&node);
            command.arg(&script);
            command
        });
    }
}

/// `env.platform` and `env.machine` need no capability on node either.
#[test]
fn the_constants_need_no_capability_on_node() {
    let Some(node) = node() else { return };
    let dir = fresh("constants");
    let js = build(&dir, "fn main[log]():\n  print(env.platform)\n  print(env.machine)\n");
    for script in [js.clone(), poisoned(&js)] {
        let out = Command::new(&node).arg(&script).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), format!("{}\n{}\n", platform(), machine()));
    }
}

/// The node build refuses each misuse with the native build's error.
#[test]
fn misuse_says_what_to_write_on_node() {
    let dir = fresh("misuse");
    for (i, (source, message, _)) in MISUSES.iter().enumerate() {
        let src = dir.join(format!("m{i}.lsc"));
        std::fs::write(&src, source).unwrap();
        let js = dir.join(format!("m{i}.mjs"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            js.to_str().unwrap(),
        ]);
        assert!(!out.status.success(), "{source}");
        assert!(
            text(&out.stderr).contains(message),
            "{source}\nwanted `{message}`, got {}",
            text(&out.stderr)
        );
    }
}
