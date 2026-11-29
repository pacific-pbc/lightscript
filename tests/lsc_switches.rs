//! Every `LSC_*` switch is read once, before any work, by one parser
//! (compiler/lsc2/lsc_switches.lsc): a value a switch takes keeps what it
//! did, unset keeps the default, and any other value stops lsc with one
//! line naming the variable, the value and what it takes, and exit 1.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc_switches")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), "fn main():\n  print(1)\n").unwrap();
    dir
}

fn check(dir: &PathBuf, vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(dir)
        .args(["check", "--dev", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TIMINGS_LOG", "off");
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().unwrap()
}

#[test]
fn a_valid_switch_value_or_none_keeps_the_check() {
    let dir = workspace("valid");
    for vars in [
        vec![],
        vec![("LSC_FIX_VERIFY", "off")],
        vec![("LSC_LINK_CACHE", "verify")],
        vec![("LSC_RUN_CACHE_LOG", "2")],
        vec![("LSC_LOWER_TYPES", "ids")],
        vec![("LSC_NODE_GAPS", "")],
    ] {
        let out = check(&dir, &vars);
        assert!(out.status.success(), "{vars:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn a_mistyped_switch_stops_lsc_before_any_work() {
    let dir = workspace("typo");
    for (name, value, takes) in [
        ("LSC_FIX_VERIFY", "Off", "fix on build: write on or off, or leave it unset for on"),
        ("LSC_NODE_GAPS", "of", "node gap warnings: write on or off, or leave it unset for on"),
        ("LSC_CHECK_CACHE", "verfy", "check cache: write off, verify or on, or leave it unset for on"),
        ("LSC_BUILD_CACHE_LOG", "yes", "build cache log: write 1 or 0, or leave it unset for 0"),
    ] {
        let out = check(&dir, &[(name, value)]);
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(out.status.code(), Some(1), "{name}={value}: {err}");
        assert_eq!(err.lines().count(), 1, "{name}={value}: {err}");
        assert_eq!(err, format!("error: {name}={value} is not a mode of lsc2's {takes}\n"), "{name}={value}");
    }
}
