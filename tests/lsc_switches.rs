//! Every `LSC_*` switch is read once, before any work, by one parser
//! (compiler/lsc/lsc_switches.lsc): a value a switch takes keeps what it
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
        (
            "LSC_COMPILER",
            "lsc2",
            "compiler: write lsc or rust, or leave it unset for lsc, where a stand-aside is an error",
        ),
    ] {
        let out = check(&dir, &[(name, value)]);
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(out.status.code(), Some(1), "{name}={value}: {err}");
        assert_eq!(err.lines().count(), 1, "{name}={value}: {err}");
        assert_eq!(err, format!("error: {name}={value} is not a mode of lsc's {takes}\n"), "{name}={value}");
    }
}

// Ungated: uses the compiler this suite already selects/builds, not the expensive
// opt-in selfcoverage post-join fixture's additional compiler build.
#[test]
fn compiler_selfcoverage_switch_is_checked_before_collector_io() {
    let dir = workspace("selfcoverage");
    let absent = dir.join("absent-lsc");
    let destination = dir.join("must-not-exist");
    for mode in [None, Some("on"), Some("off"), Some("Off"), Some("0"), Some("false")] {
        for collector in [true, false] {
            let mut command = Command::new(lsc_test_compiler::path());
            command
                .current_dir(&dir)
                .env_remove("LSC_PARENT_IDENTITY")
                .env_remove("LSC_PARENT_IDENTITY_ACK")
                .env_remove("LSC_COMPILER_SELF_COVERAGE")
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_TIMINGS_LOG", "off");
            if let Some(value) = mode {
                command.env("LSC_COMPILER_SELF_COVERAGE", value);
            }
            if collector {
                command
                    .arg("--compiler-selfcoverage")
                    .arg(&absent)
                    .args(["absent-inventory", "absent-root"])
                    .arg(&destination);
            } else {
                command.arg("--not-a-command-selfcoverage-regression");
            }
            let out = command.output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{mode:?}, collector={collector}: {err}");
            assert!(!destination.exists(), "refused entry created a run directory");
            match mode {
                Some("Off" | "0" | "false") => {
                    assert!(err.contains("LSC_COMPILER_SELF_COVERAGE"), "{mode:?}: {err}");
                    assert!(err.contains(mode.unwrap()), "{mode:?}: {err}");
                    assert!(!err.contains("absent-lsc"), "malformed switch reached IO: {err}");
                    assert!(!err.contains("usage: lsc"), "malformed switch reached dispatch: {err}");
                }
                Some("off") if collector => assert!(
                    err.contains("selfcoverage: disabled by LSC_COMPILER_SELF_COVERAGE=off"),
                    "collector ignored opt-out: {err}"
                ),
                _ if collector => {
                    assert!(err.contains("absent-lsc"), "valid mode missed operand validation: {err}");
                    assert!(!err.contains("disabled by LSC_COMPILER_SELF_COVERAGE"), "{err}");
                }
                _ => assert!(err.contains("usage: lsc"), "ordinary command behavior changed: {err}"),
            }
        }
    }
}
