//! `lsc stats` (docs/timings-log.md, "lsc stats"; compiler/lsc/stats_tool.lsc):
//! percentiles of the timings log's wall times, from given files, the
//! local log or the fleet's folder. Every test points `HOME` and
//! `XDG_STATE_HOME` at a fresh directory, but
//! `no_home_and_no_state_folder_says_so`, which removes both.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use cpu_limit::CheckedOutput;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc-stats")
        .join(format!("{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.current_dir(dir)
        .args(args)
        .env("HOME", dir.join("home"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env_remove("LSC_TIMINGS_LOG")
        .env("LSC_DIAGNOSTICS_LOG", "off");
    cmd
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).checked_output()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `path` made unreadable, or false where this user reads it anyway (root).
fn unreadable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::read(path).is_err()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn record(time: u64, command: &str, repo: &str, wall: u64) -> String {
    format!(
        "{{\"v\":1,\"time\":{time},\"source\":\"lsc\",\"command\":\"{command}\",\"repo\":\"{repo}\",\"wall_ms\":{wall}}}\n"
    )
}

fn stdout(output: &Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn files_group_by_repo_and_equal_records_each_count() {
    let dir = workspace("files");
    let t = now() - 60;
    let a = record(t, "fmt", "lightscript", 10)
        + &record(t, "fmt", "lightscript", 30)
        + &record(t, "build", "repo-a", 900);
    // b repeats a's first record, as a no-op command run twice in one
    // second writes, which counts again, and adds one with no wall time,
    // which is skipped, and one line that isn't JSON.
    let b = record(t, "fmt", "lightscript", 10)
        + &record(t, "fmt", "lightscript", 20)
        + &format!("{{\"v\":1,\"time\":{t},\"source\":\"transcript\",\"command\":\"check\"}}\n")
        + "not json\n";
    std::fs::write(dir.join("a.jsonl"), a).unwrap();
    std::fs::write(dir.join("b.jsonl"), b).unwrap();
    let out = stdout(&lsc(
        &dir,
        &["stats", "--file", "a.jsonl", "--file", "b.jsonl", "--since", "1000d", "--by", "repo"],
    ));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    let words = |line: &str| line.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    assert_eq!(words(lines[0]), ["repo", "command", "n", "p50", "p90", "p99", "max"], "{out}");
    assert_eq!(words(lines[1]), ["lightscript", "fmt", "4", "10", "30", "30", "30"], "{out}");
    assert_eq!(words(lines[2]), ["repo-a", "build", "1", "900", "900", "900", "900"], "{out}");
    assert!(lines[3].starts_with("5 records from the last 1000d in 2 files"), "{out}");
}

#[test]
fn since_repo_and_command_filter_records() {
    let dir = workspace("filter");
    let recent = now() - 60;
    let old = now() - 3 * 86400;
    let text = record(recent, "fmt", "lightscript", 10)
        + &record(old, "fmt", "lightscript", 99)
        + &record(recent, "check", "repo-a", 5);
    std::fs::write(dir.join("a.jsonl"), text).unwrap();
    let out = stdout(&lsc(&dir, &["stats", "--file", "a.jsonl", "--repo", "lightscript"]));
    assert!(out.contains("fmt      1  10"), "{out}");
    assert!(!out.contains(" 99") && !out.contains("check"), "{out:?}");
    assert_eq!(out.lines().count(), 3, "{out}");
    let out = stdout(&lsc(&dir, &["stats", "--file", "a.jsonl", "--command", "nope"]));
    assert!(out.starts_with("no records"), "{out}");
}

#[test]
fn local_reads_this_hosts_log_and_its_rotation() {
    let dir = workspace("local");
    let log = dir.join("state/lightscript");
    std::fs::create_dir_all(&log).unwrap();
    let t = now() - 60;
    std::fs::write(log.join("timings.jsonl"), record(t, "test", "lightscript", 7)).unwrap();
    std::fs::write(log.join("timings.jsonl.1"), record(t, "test", "lightscript", 9)).unwrap();
    let out = stdout(&lsc(&dir, &["stats", "--local"]));
    assert!(out.contains("test     2"), "{out}");
}

#[test]
fn local_with_no_rotation_reads_the_log_alone() {
    let dir = workspace("local-alone");
    let log = dir.join("state/lightscript");
    std::fs::create_dir_all(&log).unwrap();
    std::fs::write(log.join("timings.jsonl"), record(now() - 60, "test", "lightscript", 7)).unwrap();
    let output = lsc(&dir, &["stats", "--local"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(stderr(&output), "", "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("test     1  7"), "{output:?}");
}

#[test]
fn the_fleet_folder_is_read_and_a_missing_one_says_so() {
    let dir = workspace("fleet");
    let missing = lsc(&dir, &["stats"]);
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");
    let err = String::from_utf8_lossy(&missing.stderr);
    assert!(
        err.contains("timings-fleet") && err.contains("the folder is missing") && err.contains("--local"),
        "{err}"
    );
    let fleet = dir.join("state/lightscript/timings-fleet");
    std::fs::create_dir_all(&fleet).unwrap();
    std::fs::write(fleet.join("build-1.jsonl"), record(now() - 60, "build", "lightscript", 1500)).unwrap();
    std::fs::write(fleet.join("notes.txt"), record(now() - 60, "build", "lightscript", 1)).unwrap();
    let out = stdout(&lsc(&dir, &["stats"]));
    assert!(out.contains("build    1  1500"), "{out}");
}

#[test]
fn a_bad_flag_is_refused_with_the_usage() {
    let dir = workspace("bad");
    let output = lsc(&dir, &["stats", "--by", "file"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: lsc stats"));
}

#[test]
fn help_prints_the_usage_and_exits_0() {
    let dir = workspace("help");
    let output = lsc(&dir, &["stats", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("usage: lsc stats"), "{output:?}");
}

#[test]
fn command_keeps_only_its_rows() {
    let dir = workspace("command");
    let t = now() - 60;
    std::fs::write(
        dir.join("a.jsonl"),
        record(t, "fmt", "lightscript", 10) + &record(t, "build", "lightscript", 700),
    )
    .unwrap();
    let out = stdout(&lsc(&dir, &["stats", "--file", "a.jsonl", "--command", "build"]));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert!(lines[1].starts_with("build    1  700"), "{out}");
    assert!(!out.contains("fmt"), "{out}");
}

#[test]
fn since_refuses_a_bad_value_and_one_past_its_bound() {
    let dir = workspace("since");
    for value in ["2w", "100001h", "x"] {
        let output = lsc(&dir, &["stats", "--since", value]);
        assert_eq!(output.status.code(), Some(1), "{value}: {output:?}");
        assert!(stderr(&output).contains("`--since` takes a number then m, h or d"), "{value}: {output:?}");
    }
}

#[test]
fn local_refuses_file_and_an_off_log() {
    let dir = workspace("local-refusals");
    let output = lsc(&dir, &["stats", "--local", "--file", "a.jsonl"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("give `--local` or `--file`, not both"), "{output:?}");
    let output = command(&dir, &["stats", "--local"]).env("LSC_TIMINGS_LOG", "off").checked_output();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("the timings log is off"), "{output:?}");
}

#[test]
fn no_home_and_no_state_folder_says_so() {
    let dir = workspace("nohome");
    let output = command(&dir, &["stats"]).env_remove("HOME").env_remove("XDG_STATE_HOME").checked_output();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("neither XDG_STATE_HOME nor HOME is set"), "{output:?}");
}

#[test]
fn a_fleet_folder_with_no_jsonl_or_that_cannot_be_listed_says_so() {
    let dir = workspace("fleet-empty");
    let fleet = dir.join("state/lightscript/timings-fleet");
    std::fs::create_dir_all(&fleet).unwrap();
    std::fs::write(fleet.join("notes.txt"), "x\n").unwrap();
    let output = lsc(&dir, &["stats"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        stderr(&output).contains("no fleet data in") && stderr(&output).contains("--local"),
        "{output:?}"
    );
    // A file where the folder should be cannot be listed: the error says
    // so, not that the collector shipped nothing.
    let other = workspace("fleet-file");
    std::fs::create_dir_all(other.join("state/lightscript")).unwrap();
    std::fs::write(other.join("state/lightscript/timings-fleet"), "x\n").unwrap();
    let output = lsc(&other, &["stats"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("cannot list"), "{output:?}");
}

#[test]
fn an_unreadable_file_is_said_and_given_files_must_be_read() {
    let dir = workspace("unreadable");
    let t = now() - 60;
    let fleet = dir.join("state/lightscript/timings-fleet");
    std::fs::create_dir_all(&fleet).unwrap();
    std::fs::write(fleet.join("a.jsonl"), record(t, "fmt", "lightscript", 10)).unwrap();
    std::fs::write(fleet.join("b.jsonl"), record(t, "fmt", "lightscript", 20)).unwrap();
    // A missing --file is an error.
    let output = lsc(&dir, &["stats", "--file", "nope.jsonl"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("cannot read nope.jsonl"), "{output:?}");
    if !unreadable(&fleet.join("b.jsonl")) {
        eprintln!("skipped: this user reads a mode-000 file");
        return;
    }
    let output = lsc(&dir, &["stats"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("b.jsonl") && stderr(&output).contains("left out"), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("fmt      1  10"), "{output:?}");
    let given = fleet.join("b.jsonl");
    let output = lsc(&dir, &["stats", "--file", given.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("cannot read"), "{output:?}");
}

#[test]
fn an_unreadable_local_log_is_said_and_the_rest_is_read() {
    let dir = workspace("unreadable-local");
    let log = dir.join("state/lightscript");
    std::fs::create_dir_all(&log).unwrap();
    let t = now() - 60;
    std::fs::write(log.join("timings.jsonl"), record(t, "test", "lightscript", 7)).unwrap();
    std::fs::write(log.join("timings.jsonl.1"), record(t, "test", "lightscript", 9)).unwrap();
    if !unreadable(&log.join("timings.jsonl.1")) {
        eprintln!("skipped: this user reads a mode-000 file");
        return;
    }
    let output = lsc(&dir, &["stats", "--local"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        stderr(&output).contains("timings.jsonl.1") && stderr(&output).contains("left out"),
        "{output:?}"
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("test     1  7"), "{output:?}");
}

#[test]
fn compiler_only_flags_are_refused_not_dropped() {
    let dir = workspace("compiler-flags");
    let output = lsc(&dir, &["stats", "--unstable-computed-const", "--local"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        stderr(&output).contains("computed constants are on by default: drop `--unstable-computed-const`"),
        "{output:?}"
    );
    let output = lsc(&dir, &["stats", "--grant", "fs.read.under=.", "--local"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        stderr(&output).contains("`--grant` works only with check, build and run, not `lsc stats`"),
        "{output:?}"
    );
}

#[test]
fn a_fleet_file_that_cannot_be_read_whoever_runs_it_is_said() {
    // A folder named like a fleet file cannot be read, as root too.
    let dir = workspace("fleet-dir");
    let fleet = dir.join("state/lightscript/timings-fleet");
    std::fs::create_dir_all(fleet.join("c.jsonl")).unwrap();
    let output = lsc(&dir, &["stats"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("c.jsonl") && stderr(&output).contains("left out"), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("no records"), "{output:?}");
    // Beside a readable file, its rows print and the exit is still 1.
    std::fs::write(fleet.join("a.jsonl"), record(now() - 60, "fmt", "lightscript", 10)).unwrap();
    let output = lsc(&dir, &["stats"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("c.jsonl"), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("fmt      1  10"), "{output:?}");
}

#[test]
fn a_line_without_a_digit_time_is_skipped_at_any_since() {
    // Even the widest window keeps no record whose `time` is missing or
    // not unsigned decimal digits (docs/timings-log.md, "lsc stats" 5).
    let dir = workspace("no-time");
    let lines = concat!(
        "{\"command\":\"fmt\",\"wall_ms\":11}\n",
        "{\"time\":1.5,\"command\":\"fmt\",\"wall_ms\":12}\n",
        "{\"time\":1e3,\"command\":\"fmt\",\"wall_ms\":13}\n",
        "{\"time\":\"100\",\"command\":\"fmt\",\"wall_ms\":14}\n",
    );
    std::fs::write(dir.join("a.jsonl"), lines).unwrap();
    let output = lsc(&dir, &["stats", "--file", "a.jsonl", "--since", "100000d"]);
    assert!(stdout(&output).starts_with("no records"), "{output:?}");
    // A record with a digit time in the same file is kept.
    let mut with_one = String::from(lines);
    with_one.push_str(&record(100, "fmt", "lightscript", 15));
    std::fs::write(dir.join("a.jsonl"), with_one).unwrap();
    let output = lsc(&dir, &["stats", "--file", "a.jsonl", "--since", "100000d"]);
    let out = stdout(&output);
    assert!(out.contains("fmt      1  15"), "{output:?}");
    assert!(out.contains("1 records"), "{output:?}");
}

#[test]
fn a_local_log_that_cannot_be_read_whoever_runs_it_is_said() {
    // A folder named like the local log cannot be read, as root too, and
    // with no other records the no-records line prints and the exit is 1.
    let dir = workspace("local-dir");
    let log = dir.join("state/lightscript");
    std::fs::create_dir_all(log.join("timings.jsonl")).unwrap();
    let output = lsc(&dir, &["stats", "--local"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("timings.jsonl") && stderr(&output).contains("left out"), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("no records"), "{output:?}");
}

#[test]
fn a_fleet_month_that_ended_before_since_is_not_read() {
    // A folder named like an old month's fleet file cannot be read, as
    // root too: with `--since 24h` it is passed over by its name, unread,
    // and with a window that reaches back to its month it is read.
    let dir = workspace("fleet-month");
    let fleet = dir.join("state/lightscript/timings-fleet");
    std::fs::create_dir_all(fleet.join("build-1.agent-lsc-2020-01.jsonl")).unwrap();
    std::fs::write(fleet.join("build-2.agent-lsc.jsonl"), record(now() - 60, "fmt", "lightscript", 10))
        .unwrap();
    let output = lsc(&dir, &["stats"]);
    let out = stdout(&output);
    assert_eq!(stderr(&output), "", "{output:?}");
    assert!(out.contains("fmt      1  10"), "{output:?}");
    assert!(out.contains("in 1 files"), "{output:?}");
    let output = lsc(&dir, &["stats", "--since", "100000d"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("build-1.agent-lsc-2020-01.jsonl"), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("fmt      1  10"), "{output:?}");
    // With every fleet file older than the window, it says there are no
    // records rather than that the collector shipped none.
    std::fs::remove_file(fleet.join("build-2.agent-lsc.jsonl")).unwrap();
    let output = lsc(&dir, &["stats"]);
    assert_eq!(stdout(&output), "no records from the last 24h in 0 files\n", "{output:?}");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(stderr(&output), "", "{output:?}");
}

#[test]
fn measures_dropped_shows_when_nonzero_and_keeps_old_records_compatible() {
    let dir = workspace("measures-dropped");
    let t = now() - 60;
    // Older records without `measures_dropped` plus explicit 0 omit the
    // `dropped` column and summary-line note.
    let clean = record(t, "build", "lightscript", 400)
        + &format!(
            "{{\"v\":1,\"time\":{t},\"source\":\"lsc\",\"command\":\"fmt\",\"repo\":\"lightscript\",\"wall_ms\":15,\"measures_dropped\":0}}\n"
        );
    std::fs::write(dir.join("clean.jsonl"), clean).unwrap();
    let out = stdout(&lsc(&dir, &["stats", "--file", "clean.jsonl"]));
    let words = |line: &str| line.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    assert_eq!(words(lines[0]), ["command", "n", "p50", "p90", "p99", "max"], "{out}");
    assert!(!out.contains("dropped"), "{out}");

    // Mixing an older record (no field) with records carrying nonzero
    // `measures_dropped` sums drops per row and prints the summary total.
    let mixed = record(t, "build", "lightscript", 400)
        + &format!(
            "{{\"v\":1,\"time\":{t},\"source\":\"lsc\",\"command\":\"build\",\"repo\":\"lightscript\",\"wall_ms\":900,\"measures_dropped\":3}}\n"
        )
        + &format!(
            "{{\"v\":1,\"time\":{t},\"source\":\"lsc\",\"command\":\"build\",\"repo\":\"lightscript\",\"wall_ms\":1200,\"measures_dropped\":5}}\n"
        )
        + &record(t, "fmt", "lightscript", 10);
    std::fs::write(dir.join("mixed.jsonl"), mixed).unwrap();
    let out = stdout(&lsc(&dir, &["stats", "--file", "mixed.jsonl", "--by", "repo"]));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    assert_eq!(words(lines[0]), ["repo", "command", "n", "p50", "p90", "p99", "max", "dropped"], "{out}");
    assert_eq!(words(lines[1]), ["lightscript", "build", "3", "900", "1200", "1200", "1200", "8"], "{out}");
    assert_eq!(words(lines[2]), ["lightscript", "fmt", "1", "10", "10", "10", "10", "0"], "{out}");
    assert_eq!(lines[3], "4 records from the last 24h in 1 files, 8 measures dropped", "{out}");
}
