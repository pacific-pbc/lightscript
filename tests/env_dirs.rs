//! S1-17: `env.cwd()`, `env.homeDir()`, `env.tempDir()`, `env.configDir()`
//! and `env.hostname()`, and the constants `env.platform` and
//! `env.machine`, natively (docs/reference.md, "Host facts").
//! tests/node_env_dirs.rs runs the same program in the same environments
//! on node and expects the same lines. The freestanding build's refusal of
//! the constants went with the Rust lsc's sources.

mod env_dirs_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use env_dirs_common::*;
use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    fresh_in("env-dirs", name)
}

/// Builds `source` natively with `lsc build --dev` into `dir/main`.
fn build(dir: &std::path::Path, source: &str) -> PathBuf {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    exe
}

/// Each fact, in each environment of `cases()`: the variables' values
/// trimmed of trailing slashes, an empty or overlong one ignored, a
/// relative `XDG_CONFIG_HOME` ignored, and the account's home when `HOME`
/// is not set.
#[test]
fn host_facts_follow_the_environment_natively() {
    let dir = fresh("cases");
    let exe = build(&dir, FACTS_PROGRAM);
    check_cases(&dir, true, || Command::new(&exe));
}

/// A working directory removed after the program's shell entered it has no
/// path: `env.cwd()` is an IoError of kind "notFound", and the other facts
/// still answer.
#[test]
fn a_removed_working_directory_is_a_not_found_error_natively() {
    let dir = fresh("removed");
    let exe = build(&dir, FACTS_PROGRAM);
    let gone = dir.join("gone");
    std::fs::create_dir(&gone).unwrap();
    let out = Command::new("/bin/sh")
        .args(["-c", "cd \"$1\" && rmdir \"$1\" && exec \"$2\"", "sh"])
        .arg(&gone)
        .arg(&exe)
        .env("HOME", "/h")
        .env("TMPDIR", "/t")
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "cwd notFound: I/O failed: no such file or directory (ENOENT)", "{stdout}");
    assert_eq!(&lines[1..4], ["home /h", "temp /t", "config /h/.config"], "{stdout}");
}

/// A working directory of PATH_MAX - 1 bytes is its path, and one of
/// PATH_MAX + 1 bytes "I/O failed", as on node (tests/node_env_dirs.rs).
#[test]
fn the_working_directory_stops_at_path_max_natively() {
    let dir = fresh("path-max");
    let exe = build(&dir, FACTS_PROGRAM);
    check_path_max(&dir, || Command::new(&exe));
}

/// A directory removed while the program runs in it is "notFound" at the
/// next `env.cwd()`.
#[test]
fn a_directory_removed_while_running_is_not_found_natively() {
    let dir = fresh("removed-running");
    let exe = build(&dir, REMOVED_PROGRAM);
    check_removed_while_running(&dir, || Command::new(&exe));
}

/// `env.platform` and `env.machine` are the build's: they need no
/// capability and compare as Strings.
#[test]
fn the_constants_need_no_capability_natively() {
    let dir = fresh("constants");
    let source = "fn main[log]():\n  print(env.platform)\n  print(env.machine)\n  if env.platform == \"darwin\":\n    print(\"mac\")\n  elif env.platform == \"linux\":\n    print(\"linux\")\n  print(env.machine != \"arm64\")\n";
    let exe = build(&dir, source);
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let word = if platform() == "darwin" { "mac" } else { "linux" };
    assert_eq!(
        text(&out.stdout),
        format!("{}\n{}\n{word}\n{}\n", platform(), machine(), machine() != "arm64")
    );
}

/// `lsc check --dev` of `source`, written to `<name>.lsc` in `dir`.
fn check(dir: &std::path::Path, name: &str, source: &str) -> Output {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    lsc(&["check", "--dev", src.to_str().unwrap()])
}

/// Each misuse names what to write instead.
#[test]
#[ignore = "lsc gap: lsc check --dev does not yet name what to write instead of a misuse"]
fn misuse_says_what_to_write() {
    let dir = fresh("misuse");
    for (i, (source, message, help)) in MISUSES.iter().enumerate() {
        let out = check(&dir, &format!("m{i}"), source);
        assert!(!out.status.success(), "accepted:\n{source}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(message), "{source}\nwanted `{message}`, got `{stderr}`");
        assert!(help.is_empty() || stderr.contains(help), "{source}\nwanted help `{help}`, got {stderr}");
    }
}

/// The errors name `lsc doc capabilities`, where the operations are.
#[test]
fn the_errors_name_the_capabilities_topic() {
    let dir = fresh("topic");
    for (i, source) in [
        "fn main[env, log]():\n  print(env.home)\n",
        "fn main[env, log]():\n  print(env.cwd)\n",
        "fn main[log]():\n  print(env.platform == \"macos\")\n",
        "fn main[log]():\n  print(env.machine == \"aarch64\")\n",
        "fn main[env, log]():\n  print(env.homedir())\n",
    ]
    .iter()
    .enumerate()
    {
        let src = dir.join(format!("m{i}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(!out.status.success(), "{source}");
        assert!(text(&out.stderr).contains("`lsc doc capabilities`"), "{source}\n{}", text(&out.stderr));
    }
}

/// The forms the reference shows check.
#[test]
fn the_documented_forms_check() {
    let dir = fresh("documented");
    for (i, source) in [
        "fn main[env, log]():\n  dir = env.configDir()\n  if dir is IoError:\n    log.error(dir.message)\n    return\n  print(dir + \"/myapp\")\n",
        "fn main[env, log]():\n  print(env.tempDir())\n",
        "fn f() -> bool:\n  env.platform == \"darwin\" and env.machine == \"arm64\"\nfn main(): pass\n",
        "fn f[env]() -> str | IoError:\n  env.cwd()\nfn main(): pass\n",
        "fn f[env]() -> str | IoError:\n  env.hostname()\nfn main(): pass\n",
        "fn f[env]() -> str | IoError:\n  env.homeDir()\nfn main(): pass\n",
        // A local named `env` is a value like any other.
        "struct Box:\n  platform: str\nfn main[log]():\n  env = Box(platform: \"x\")\n  print(env.platform)\n",
    ]
    .iter()
    .enumerate()
    {
        let out = check(&dir, &format!("d{i}"), source);
        assert!(out.status.success(), "{source}\n{}", text(&out.stderr));
    }
}
