//! The load warning (compiler/lsc2/load_warning.lsc; docs/reference.md,
//! "Commands", item 18): `lsc build`, `check` and `test` print one line
//! saying to run the work on a PR-isolated build host when the host's 1-minute load is above twice its
//! online CPUs. When writing the warning succeeds, stdout, the rest of
//! stderr and the exit status are unchanged; a failed warning write
//! follows the normal stdio rules (141 for a broken pipe, 1 for another
//! failure), which the last two tests pin. Each test reads a fake
//! /proc/loadavg (`LSC_LOADAVG_FILE`) and a fake CPU list
//! (`LSC_CPU_ONLINE_FILE`), and puts a fake host picker (`PICKER`) on PATH.
//! .cargo/config.toml turns the warning off for the other tests, so each
//! command here removes `LSC_LOAD_WARNING`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use cpu_limit::{CheckedOutput, CheckedStatus};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The older host picker's binary, which load_warning.lsc still looks for on
/// PATH as the fallback for `LSC_LOAD_WARNING_HINT` until that fallback goes
/// (host_settings.lsc), so these tests name it here alone.
const PICKER: &str = "pick-host";

/// A fresh directory for one test, with `main.lsc`, `count/cpus.lsc` (prints
/// `env.cpuCount()`), `bad.lsc` (a check error), a fake host picker in
/// `bin/`, a link to it in `linked/`, a folder named like the picker in
/// `folder/`, an empty `empty/`, and a `cpus` list of 4 CPUs (`0-3`).
fn workspace(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc2-load-warning")
        .join(format!("{name}-{}-{nanos}", std::process::id()));
    for sub in ["bin", "empty", "linked", "count"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::create_dir_all(dir.join("folder").join(PICKER)).unwrap();
    let fake = dir.join("bin").join(PICKER);
    std::fs::write(&fake, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&fake, dir.join("linked").join(PICKER)).unwrap();
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  _ <= log.out(\"hi\")\n").unwrap();
    std::fs::write(dir.join("bad.lsc"), "fn main[log]():\n  _ <= log.out(nope)\n").unwrap();
    std::fs::write(
        dir.join("count/cpus.lsc"),
        "fn main[env, log]():\n  _ <= log.out(env.cpuCount().text())\n",
    )
    .unwrap();
    std::fs::write(dir.join("cpus"), "0-3\n").unwrap();
    dir
}

/// `lsc <args>` in `dir`, reading a load of `load` on 4 online CPUs, with
/// `path` before the system's folders on PATH.
fn command_on(dir: &Path, args: &[&str], load: &str, path: &str, env: &[(&str, &str)]) -> Command {
    std::fs::write(dir.join("loadavg"), format!("{load} 1.00 1.00 1/100 1234\n")).unwrap();
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.current_dir(dir)
        .args(args)
        .env("PATH", format!("{path}:/usr/bin:/bin"))
        .env("LSC_LOADAVG_FILE", dir.join("loadavg"))
        .env("LSC_CPU_ONLINE_FILE", dir.join("cpus"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env_remove("LSC_LOAD_WARNING")
        .env_remove("LSC_PARENT_IDENTITY")
        .env_remove("PICK_HOST")
        .env_remove("PICK_JOBS")
        .env_remove("LSC_RESERVED_HOST")
        .env_remove("LSC_RESERVED_JOBS")
        .env_remove("LSC_LOAD_WARNING_HINT")
        .env_remove("LSC_CI_PIDS")
        .env_remove("LSC_TEST_COMPILER");
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd
}

fn lsc_on(dir: &Path, args: &[&str], load: &str, path: &str, env: &[(&str, &str)]) -> Output {
    command_on(dir, args, load, path, env).checked_output()
}

/// `lsc_on` with the fake picker's folder on PATH.
fn lsc(dir: &Path, args: &[&str], load: &str, env: &[(&str, &str)]) -> Output {
    lsc_on(dir, args, load, dir.join("bin").to_str().unwrap(), env)
}

const MARK: &str = "this host is at";

fn warnings(output: &Output) -> usize {
    String::from_utf8_lossy(&output.stderr).lines().filter(|l| l.contains(MARK)).count()
}

/// Standard error without the warning's line.
fn rest(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|l| !l.contains(MARK))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The CPU count the warning's line reports.
fn reported_cpus(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let line = stderr.lines().find(|l| l.contains(MARK)).unwrap_or_else(|| panic!("no warning: {output:?}"));
    line.split(" on ").nth(1).unwrap().split(' ').next().unwrap().to_string()
}

/// Above twice 4 CPUs.
const HIGH: &str = "8.01";
/// At twice 4 CPUs: no warning.
const AT: &str = "8.00";
/// Above twice any test host's CPUs.
const HUGE: &str = "100000.00";

#[test]
fn a_high_load_prints_one_line_and_changes_nothing_else() {
    let dir = workspace("high");
    let loaded = lsc(&dir, &["check", "main.lsc"], HIGH, &[]);
    let calm = lsc(&dir, &["check", "main.lsc"], AT, &[]);
    assert!(loaded.status.success(), "{loaded:?}");
    assert!(calm.status.success(), "{calm:?}");
    assert_eq!(warnings(&loaded), 1, "{loaded:?}");
    assert_eq!(warnings(&calm), 0, "{calm:?}");
    assert_eq!(loaded.stdout, calm.stdout);
    assert_eq!(rest(&loaded), rest(&calm));
    let stderr = String::from_utf8_lossy(&loaded.stderr).to_string();
    let line = stderr.lines().find(|l| l.contains(MARK)).unwrap();
    assert_eq!(
        line,
        "warning: this host is at 8.01 on 4 online CPUs; run `lsc check <paths>` on a PR-isolated build host instead, started from a trusted checkout of main, never from the candidate checkout"
    );
}

#[test]
fn the_host_count_falls_back_to_the_cpus_lsc_may_use() {
    let dir = workspace("fallback");
    let counted = lsc(&dir, &["run", "count/cpus.lsc"], AT, &[]);
    assert!(counted.status.success(), "{counted:?}");
    let own = String::from_utf8_lossy(&counted.stdout).trim().to_string();
    for list in [None, Some("garbage\n"), Some("")] {
        let env: Vec<(&str, &str)> = match list {
            None => vec![("LSC_CPU_ONLINE_FILE", "/no/such/online")],
            Some(text) => {
                std::fs::write(dir.join("cpus"), text).unwrap();
                vec![]
            }
        };
        let loaded = lsc(&dir, &["check", "main.lsc"], HUGE, &env);
        assert!(loaded.status.success(), "{list:?}: {loaded:?}");
        assert_eq!(reported_cpus(&loaded), own, "{list:?}: {loaded:?}");
    }
    // Below twice any count, an unreadable or malformed list warns of
    // nothing.
    for env in [vec![("LSC_CPU_ONLINE_FILE", "/no/such/online")], vec![]] {
        std::fs::write(dir.join("cpus"), "x\n").unwrap();
        let calm = lsc(&dir, &["check", "main.lsc"], "1.00", &env);
        assert!(calm.status.success(), "{env:?}: {calm:?}");
        assert_eq!(warnings(&calm), 0, "{env:?}: {calm:?}");
    }
    std::fs::write(dir.join("cpus"), "x\n").unwrap();
    let loaded = lsc(&dir, &["check", "main.lsc"], HUGE, &[]);
    assert_eq!(warnings(&loaded), 1, "{loaded:?}");
    // A host with more online CPUs than the load's half is calm.
    std::fs::write(dir.join("cpus"), "0-63\n").unwrap();
    let calm = lsc(&dir, &["check", "main.lsc"], "100.00", &[]);
    assert!(calm.status.success(), "{calm:?}");
    assert_eq!(warnings(&calm), 0, "{calm:?}");
}

#[test]
fn build_and_test_warn_too_and_a_failed_check_keeps_its_status_and_stderr() {
    let dir = workspace("commands");
    let built = lsc(&dir, &["build", "main.lsc", "-o", "main"], HIGH, &[]);
    assert!(built.status.success(), "{built:?}");
    assert_eq!(warnings(&built), 1, "{built:?}");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t/a.test.lsc"), "describe \"a\":\n  it \"passes\":\n    pass\n").unwrap();
    // `lsc test` starts a child lsc for each test build, which says
    // nothing (`LSC_PARENT_IDENTITY`): one line in all.
    let tested = lsc(&dir, &["test", "t"], HIGH, &[]);
    assert!(tested.status.success(), "{tested:?}");
    assert_eq!(warnings(&tested), 1, "{tested:?}");
    let loaded = lsc(&dir, &["check", "bad.lsc"], HIGH, &[]);
    let calm = lsc(&dir, &["check", "bad.lsc"], AT, &[]);
    assert_eq!(loaded.status.code(), Some(1), "{loaded:?}");
    assert_eq!(calm.status.code(), Some(1), "{calm:?}");
    assert_eq!(loaded.stdout, calm.stdout);
    assert_eq!(rest(&loaded), rest(&calm));
    assert_eq!(warnings(&loaded), 1, "{loaded:?}");
}

#[test]
fn it_is_quiet_without_pick_host_when_off_and_where_lsc_was_placed() {
    let dir = workspace("quiet");
    let no_pick_host = lsc_on(&dir, &["check", "main.lsc"], HIGH, dir.join("empty").to_str().unwrap(), &[]);
    assert!(no_pick_host.status.success(), "{no_pick_host:?}");
    assert_eq!(warnings(&no_pick_host), 0, "{no_pick_host:?}");
    for (name, value) in [
        ("LSC_LOAD_WARNING", "off"),
        ("PICK_HOST", "build-8"),
        ("PICK_JOBS", "8"),
        ("LSC_RESERVED_HOST", "build-8"),
        ("LSC_RESERVED_JOBS", "8"),
        ("LSC_CI_PIDS", "/x"),
        ("LSC_TEST_COMPILER", "/x/lsc"),
    ] {
        let quiet = lsc(&dir, &["check", "main.lsc"], HIGH, &[(name, value)]);
        assert!(quiet.status.success(), "{name}: {quiet:?}");
        assert_eq!(warnings(&quiet), 0, "{name}: {quiet:?}");
    }
    let unreadable = lsc(&dir, &["check", "main.lsc"], HIGH, &[("LSC_LOADAVG_FILE", "/no/such/loadavg")]);
    assert!(unreadable.status.success(), "{unreadable:?}");
    assert_eq!(warnings(&unreadable), 0, "{unreadable:?}");
    // A trailing dot is no load, though it would be far above the
    // threshold.
    let malformed = lsc(&dir, &["check", "main.lsc"], "100000.", &[]);
    assert!(malformed.status.success(), "{malformed:?}");
    assert_eq!(warnings(&malformed), 0, "{malformed:?}");
    // `run` does not warn, and its child check, a real child of lsc
    // (`LSC_PARENT_IDENTITY`), says nothing either.
    let run = lsc(&dir, &["run", "main.lsc"], HIGH, &[]);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(warnings(&run), 0, "run warns: {run:?}");
}

#[test]
fn the_hosts_hint_turns_the_warning_on_and_is_its_advice() {
    let dir = workspace("hint");
    let hinted = lsc_on(
        &dir,
        &["check", "main.lsc"],
        HIGH,
        dir.join("empty").to_str().unwrap(),
        &[("LSC_LOAD_WARNING_HINT", "run it with our runner: run-it lsc <command> <paths>")],
    );
    assert!(hinted.status.success(), "{hinted:?}");
    assert_eq!(warnings(&hinted), 1, "{hinted:?}");
    let stderr = String::from_utf8_lossy(&hinted.stderr).to_string();
    let line = stderr.lines().find(|l| l.contains(MARK)).unwrap();
    assert_eq!(
        line,
        "warning: this host is at 8.01 on 4 online CPUs; run it with our runner: run-it lsc <command> <paths>"
    );
}

#[test]
fn pick_host_on_path_is_a_file_or_a_link_never_a_folder_or_the_working_folder() {
    let dir = workspace("path");
    // The warning ignores an empty PATH entry even when the working folder
    // contains the picker.
    std::fs::copy(dir.join("bin").join(PICKER), dir.join(PICKER)).unwrap();
    let empty_entry = lsc_on(&dir, &["check", "main.lsc"], HIGH, "", &[]);
    assert!(empty_entry.status.success(), "{empty_entry:?}");
    assert_eq!(warnings(&empty_entry), 0, "{empty_entry:?}");
    let folder = lsc_on(&dir, &["check", "main.lsc"], HIGH, dir.join("folder").to_str().unwrap(), &[]);
    assert!(folder.status.success(), "{folder:?}");
    assert_eq!(warnings(&folder), 0, "{folder:?}");
    let linked = lsc_on(&dir, &["check", "main.lsc"], HIGH, dir.join("linked").to_str().unwrap(), &[]);
    assert!(linked.status.success(), "{linked:?}");
    assert_eq!(warnings(&linked), 1, "{linked:?}");
}

/// The exit status of `lsc check main.lsc` at `load` with its stderr a
/// pipe whose reader closed before lsc started.
fn status_with_closed_stderr(dir: &Path, load: &str) -> Option<i32> {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    command_on(dir, &["check", "main.lsc"], load, dir.join("bin").to_str().unwrap(), &[])
        .stdout(Stdio::null())
        .stderr(writer)
        .checked_status()
        .code()
}

#[test]
fn a_failed_warning_write_follows_the_stdio_rules_on_a_closed_pipe() {
    let dir = workspace("pipe");
    assert_eq!(status_with_closed_stderr(&dir, AT), Some(0), "a calm check writes no stderr");
    assert_eq!(
        status_with_closed_stderr(&dir, HIGH),
        Some(141),
        "the warning's write to a closed pipe is 141"
    );
}

#[test]
fn a_failed_warning_write_follows_the_stdio_rules_on_dev_full() {
    if !Path::new("/dev/full").exists() {
        return;
    }
    let dir = workspace("full");
    let status = |load: &str| {
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        command_on(&dir, &["check", "main.lsc"], load, dir.join("bin").to_str().unwrap(), &[])
            .stdout(Stdio::null())
            .stderr(full)
            .checked_status()
            .code()
    };
    assert_eq!(status(AT), Some(0), "a calm check writes no stderr");
    assert_eq!(status(HIGH), Some(1), "the warning's write to /dev/full is 1");
}
