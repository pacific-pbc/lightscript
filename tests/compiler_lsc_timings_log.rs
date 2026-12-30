//! lsc's timings log (docs/timings-log.md; compiler/lsc/timings_log.lsc):
//! each `fmt`, `check`, `build`, `run` and `test` appends one JSON line of
//! counts and times. Every test points `LSC_TIMINGS_LOG` (or `HOME` and
//! `XDG_STATE_HOME`) at a fresh directory, so no test touches the home
//! directory.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/json.rs"]
mod json;

mod cpu_limit;

use cpu_limit::{CheckedOutput, CheckedStatus};
use json::Json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// A fresh directory for one test, made with one mkdir directly in the
/// system's temporary folder (never a shared, predictable parent), so the
/// test made it and holds its name; its mode is then set outright, so its
/// own permissions do not depend on the runner's umask. Under the
/// temporary folder rather than the target folder, since Cargo's target
/// folder is usually inside this checkout, whose `.git` the log would
/// find above it.
fn workspace(name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("lsc-timings-log-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

/// A checkout's `.git` in `dir`, as git lays one out: on branch `main` at
/// `HEAD`, with its remote's URL holding a user and a token.
fn fake_git(dir: &Path) {
    let git = dir.join(".git");
    std::fs::create_dir_all(git.join("refs/heads")).unwrap();
    std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(git.join("refs/heads/main"), format!("{HEAD}\n")).unwrap();
    std::fs::write(
        git.join("config"),
        concat!(
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://someone:hunter2",
            "@forge.example/org/lightscript.git\n",
        ),
    )
    .unwrap();
}

/// `lsc` in `dir`, with its state, caches and lane label under `dir`.
fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.current_dir(dir)
        .args(args)
        .env("HOME", dir.join("home"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("PO_AGENT", "test-lane")
        .env_remove("LSC_AGENT")
        .env_remove("LSC_TIMINGS_LOG")
        .env_remove("LSC_TIMINGS_LOG_MAX_BYTES")
        .env("LSC_DIAGNOSTICS_LOG", "off");
    cmd
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).checked_output()
}

fn log_path(dir: &Path) -> PathBuf {
    dir.join("state/lightscript/timings.jsonl")
}

fn records(log: &Path) -> Vec<Json> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.lines().map(|line| json::parse(line).unwrap_or_else(|e| panic!("{e}: {line}"))).collect()
}

fn text<'a>(json: &'a Json, name: &str) -> &'a str {
    json.get(name).and_then(Json::as_str).unwrap_or_else(|| panic!("no `{name}` in {json:?}"))
}

fn number(json: &Json, name: &str) -> u64 {
    match json.get(name) {
        Some(Json::Number(n)) => n.parse().unwrap(),
        other => panic!("`{name}` is {other:?}"),
    }
}

const HELLO: &str = "fn main[log]():\n  log(\"hi\")\n";

#[test]
fn fmt_writes_one_record_of_counts_with_the_repo_and_no_path_or_secret() {
    let dir = workspace("fmt");
    fake_git(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.lsc"), HELLO).unwrap();
    let output = command(&dir.join("src"), &["fmt", "--check", "main.lsc"])
        .env("XDG_STATE_HOME", dir.join("state"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    let raw = std::fs::read_to_string(log_path(&dir)).unwrap();
    assert!(!raw.contains(dir.to_str().unwrap()), "a path in {raw}");
    assert!(!raw.contains("main.lsc"), "a file name in {raw}");
    assert!(!raw.contains("hunter2") && !raw.contains("someone"), "the URL's secret in {raw}");
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    let r = &records[0];
    assert_eq!(number(r, "v"), 1);
    assert_eq!(text(r, "source"), "lsc");
    assert_eq!(text(r, "command"), "fmt");
    assert_eq!(text(r, "repo"), "lightscript");
    assert_eq!(text(r, "head"), HEAD);
    assert_eq!(number(r, "files"), 1);
    assert_eq!(number(r, "lines"), 2);
    assert_eq!(number(r, "exit"), 0);
    assert_eq!(text(r, "lane"), "test-lane");
    assert!(!text(r, "lsc").is_empty());
    assert!(number(r, "time") > 1_700_000_000);
    let _ = number(r, "wall_ms");
    assert!(r.get("measures_dropped").is_none(), "unexpected drops in {r:?}");
}

#[test]
fn a_worktree_and_packed_refs_give_the_repo_and_head() {
    let dir = workspace("worktree");
    let main_git = dir.join("main/.git");
    std::fs::create_dir_all(main_git.join("worktrees/wt")).unwrap();
    std::fs::write(
        main_git.join("config"),
        "[remote \"origin\"]\n\turl = git@forge.example:org/some-repo.git\n",
    )
    .unwrap();
    std::fs::write(main_git.join("packed-refs"), format!("# pack-refs\n{HEAD} refs/heads/topic\n")).unwrap();
    std::fs::write(main_git.join("worktrees/wt/HEAD"), "ref: refs/heads/topic\n").unwrap();
    std::fs::write(main_git.join("worktrees/wt/commondir"), "../..\n").unwrap();
    std::fs::create_dir_all(dir.join("wt")).unwrap();
    std::fs::write(dir.join("wt/.git"), format!("gitdir: {}\n", main_git.join("worktrees/wt").display()))
        .unwrap();
    std::fs::write(dir.join("wt/main.lsc"), HELLO).unwrap();
    let output = command(&dir.join("wt"), &["fmt", "--check", "main.lsc"])
        .env("XDG_STATE_HOME", dir.join("state"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(text(&records[0], "repo"), "some-repo");
    assert_eq!(text(&records[0], "head"), HEAD);
}

#[test]
fn off_writes_nothing_and_a_path_moves_the_log() {
    let dir = workspace("off");
    // A git directory with no remote bounds the fixture.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), format!("{HEAD}\n")).unwrap();
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let output =
        command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", "off").checked_output();
    assert!(output.status.success(), "{output:?}");
    assert!(!log_path(&dir).exists());
    let moved = dir.join("elsewhere/t.jsonl");
    let output =
        command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", &moved).checked_output();
    assert!(output.status.success(), "{output:?}");
    assert!(!log_path(&dir).exists());
    assert_eq!(records(&moved).len(), 1);
    // This fixture's git directory has no remote, so the record omits repo.
    assert!(records(&moved)[0].get("repo").is_none());
    assert_eq!(text(&records(&moved)[0], "head"), HEAD);
}

#[test]
fn a_failed_check_records_its_exit_status_and_its_output_is_unchanged() {
    let dir = workspace("check");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  log(nope)\n").unwrap();
    let logged = lsc(&dir, &["check", "main.lsc"]);
    let quiet = command(&dir, &["check", "main.lsc"]).env("LSC_TIMINGS_LOG", "off").checked_output();
    assert_eq!(logged.status.code(), quiet.status.code());
    assert_eq!(logged.stdout, quiet.stdout);
    assert_eq!(logged.stderr, quiet.stderr);
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(text(&records[0], "command"), "check");
    assert_eq!(number(&records[0], "exit"), 1);
    // It read its one file before the check failed.
    assert_eq!(number(&records[0], "files"), 1, "{:?}", records[0]);
    assert_eq!(number(&records[0], "lines"), 2, "{:?}", records[0]);
}

/// `check --each` writes one record, its own, and its children hand it
/// their measures (compiler/lsc/check_each.lsc, `eachMeasuresSent`), so
/// the record holds the batch's wall time and status and the children's
/// files, lines and `check` phase, summed. Before, the children checked with
/// the log off and their counts, the check cutoff's among them, were lost.
/// A passing and a failing batch, each with and without the front door,
/// which runs `--each` in its own process.
#[test]
fn check_each_writes_one_record_with_its_childrens_counts_summed() {
    for (front, failing) in [(false, false), (true, false), (false, true), (true, true)] {
        let dir = workspace(&format!("each-{front}-{failing}"));
        std::fs::write(dir.join("a.lsc"), HELLO).unwrap();
        let b = if failing { "fn main[log]():\n  log(nope)\n" } else { HELLO };
        std::fs::write(dir.join("b.lsc"), b).unwrap();
        let args = ["check", "--each", "a.lsc", "b.lsc"];
        let output = if front { front_door(&dir, &args) } else { lsc(&dir, &args) };
        assert_eq!(output.status.success(), !failing, "front {front}, failing {failing}: {output:?}");
        let records = records(&log_path(&dir));
        assert_eq!(records.len(), 1, "front {front}, failing {failing}: {records:?}");
        let r = &records[0];
        assert_eq!(text(r, "command"), "check", "{r:?}");
        let status = u64::try_from(output.status.code().unwrap()).unwrap();
        assert_eq!(number(r, "exit"), status, "{r:?}");
        let _ = number(r, "wall_ms");
        // Each child read one source; the record sums them.
        assert!(number(r, "files") >= 2, "front {front}, failing {failing}: {r:?}");
        if !failing {
            assert!(r.get("phases").and_then(|p| p.get("check")).is_some(), "{r:?}");
        }
    }
}

/// `--each`'s fix pass checks a fixed program again with no handoff, and
/// the program keeps its first check's measures (check_each.lsc,
/// `eachRun`'s fix pass), so each program is counted once: a batch of one
/// program that passes and one that `lsc fix` repairs records `files` 2.
/// The fix pass runs outside CI, so every CI variable and `LSC_FIX` go.
#[test]
fn check_each_counts_a_fixed_program_once() {
    let dir = workspace("each-fixed");
    std::fs::write(
        dir.join("a.lsc"),
        "fn main[log]() -> int in 0..255:\n  x = 1\n  x = 2\n  log(f'x is ${x}')\n  3\n",
    )
    .unwrap();
    std::fs::write(dir.join("b.lsc"), HELLO).unwrap();
    let mut cmd = command(&dir, &["check", "--each", "a.lsc", "b.lsc"]);
    for name in [
        "CI",
        "JENKINS_URL",
        "TF_BUILD",
        "TEAMCITY_VERSION",
        "LSC_FIX",
        "USER",
        "MAC_CI_SANDBOX",
        "PICK_HOST",
        "LSC_RESERVED_HOST",
        "LSC_STRICT_RUNNER",
        "LSC_FIX_VERIFY",
    ] {
        cmd.env_remove(name);
    }
    let output = cmd.checked_output();
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(
        err.contains("lsc fix --errors-only --automatic --root-only --prod-prints a.lsc"),
        "the fix pass ran: {err}"
    );
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(number(&records[0], "files"), 2, "each program once: {records:?}");
}

#[test]
fn a_build_records_its_phases_and_the_cache_miss_then_hit() {
    let dir = workspace("build");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    for _ in 0..2 {
        let output = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
        assert!(output.status.success(), "{output:?}");
    }
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    let (first, second) = (&records[0], &records[1]);
    assert_eq!(text(first, "command"), "build");
    assert_eq!(number(first, "cache_misses"), 1, "{first:?}");
    assert_eq!(number(second, "cache_hits"), 1, "{second:?}");
    assert!(number(first, "files") >= 1);
    assert!(number(first, "lines") >= 2);
    let phases = first.get("phases").unwrap_or_else(|| panic!("no phases in {first:?}"));
    for phase in ["load", "cache", "parse", "typecheck", "link"] {
        assert!(phases.get(phase).is_some(), "no `{phase}` in {first:?}");
    }
    assert!(second.get("phases").and_then(|p| p.get("parse")).is_none(), "a hit parsed: {second:?}");
    assert!(first.get("measures_dropped").is_none(), "unexpected drops in {first:?}");
    assert!(second.get("measures_dropped").is_none(), "unexpected drops in {second:?}");
}

#[test]
fn run_and_test_are_recorded() {
    let dir = workspace("run");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let output = lsc(&dir, &["run", "main.lsc"]);
    assert!(output.status.success(), "{output:?}");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t/a.test.lsc"), "describe \"a\":\n  it \"passes\":\n    pass\n").unwrap();
    let output = lsc(&dir, &["test", "t"]);
    assert!(output.status.success(), "{output:?}");
    let records = records(&log_path(&dir));
    let commands: Vec<&str> = records.iter().map(|r| text(r, "command")).collect();
    assert_eq!(commands, ["run", "test"], "{records:?}");
    let run = &records[0];
    let phases = run.get("phases").unwrap();
    assert!(phases.get("run").is_some(), "{run:?}");
    assert_eq!(number(run, "cache_hits") + number(run, "cache_misses"), 1, "{run:?}");
    assert_eq!(number(&records[1], "files"), 1, "{records:?}");
}

/// `lsc test`'s record holds the phases of the builds it ran: each build
/// child hands its measures to its parent (compiler/lsc/run.lsc,
/// `lscPair`'s `measures`), which sums them by phase, and writes no record
/// of its own. Two test files make two builds, so the record is one line
/// for the whole run, with the phases a build records.
#[test]
fn a_test_record_holds_its_builds_phases() {
    let dir = workspace("test-phases");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t/a.test.lsc"), "describe \"a\":\n  it \"passes\":\n    pass\n").unwrap();
    std::fs::write(dir.join("t/b.lsc"), HELLO).unwrap();
    let output = lsc(&dir, &["test", "t/a.test.lsc", "t/b.lsc"]);
    assert!(output.status.success(), "{output:?}");
    let records = records(&log_path(&dir));
    let commands: Vec<&str> = records.iter().map(|r| text(r, "command")).collect();
    assert_eq!(commands, ["test"], "{records:?}");
    let phases = records[0].get("phases").unwrap_or_else(|| panic!("no phases in {records:?}"));
    for phase in ["parse", "typecheck", "link"] {
        assert!(phases.get(phase).is_some(), "no `{phase}` in {records:?}");
    }
}

#[test]
fn the_log_rotates_at_its_limit() {
    let dir = workspace("rotate");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    for _ in 0..3 {
        let output = command(&dir, &["fmt", "--check", "main.lsc"])
            .env("LSC_TIMINGS_LOG_MAX_BYTES", "10")
            .checked_output();
        assert!(output.status.success(), "{output:?}");
    }
    let log = log_path(&dir);
    assert_eq!(records(&log).len(), 1);
    assert_eq!(records(&PathBuf::from(format!("{}.1", log.display()))).len(), 1);
}

#[test]
fn other_commands_are_not_recorded() {
    let dir = workspace("other");
    let output = lsc(&dir, &["--version"]);
    assert!(output.status.success(), "{output:?}");
    assert!(!log_path(&dir).exists());
}

/// `lsc` with the front door on: started as `lsc` with no
/// `LSC_TEST_COMPILER` in its environment, as on every user's machine.
/// With the front door enabled, build, fmt and check without --each run in
/// a child lsc (front.lsc, `wrappedRun`); check --each runs in the parent
/// and starts its own children.
fn front_door(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = command(dir, args);
    cmd.env_remove("LSC_TEST_COMPILER").env_remove("LSC_COMPILER").env_remove("LSC_FRONT_DOOR");
    cmd.checked_output()
}

#[test]
fn through_the_front_door_each_command_writes_one_record() {
    // The front door opens only for a binary named `lsc` (front.lsc,
    // `startedAsLsc`).
    let compiler = Path::new(lsc_test_compiler::path());
    assert_eq!(compiler.file_name().and_then(|n| n.to_str()), Some("lsc"), "{}", compiler.display());
    let dir = workspace("front");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    for args in
        [&["fmt", "--check", "main.lsc"][..], &["check", "main.lsc"], &["build", "main.lsc", "-o", "main"]]
    {
        let output = front_door(&dir, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
    }
    let records = records(&log_path(&dir));
    let commands: Vec<&str> = records.iter().map(|r| text(r, "command")).collect();
    assert_eq!(commands, ["fmt", "check", "build"], "{records:?}");
    for r in &records {
        assert_eq!(number(r, "exit"), 0, "{r:?}");
    }
    // The child's measures reached the outer lsc's record.
    let (fmt, check, build) = (&records[0], &records[1], &records[2]);
    assert_eq!((number(fmt, "files"), number(fmt, "lines")), (1, 2), "{fmt:?}");
    assert_eq!(number(check, "files"), 1, "{check:?}");
    assert!(check.get("phases").and_then(|p| p.get("check")).is_some(), "{check:?}");
    assert!(build.get("phases").and_then(|p| p.get("load")).is_some(), "{build:?}");
    assert_eq!(number(build, "cache_misses"), 1, "{build:?}");
    assert!(number(build, "files") >= 1, "{build:?}");
}

#[test]
fn a_write_that_fails_leaves_the_output_and_status_as_they_were() {
    let dir = workspace("failed-write");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  log(nope)\n").unwrap();
    std::fs::write(dir.join("a-file"), "").unwrap();
    let quiet = command(&dir, &["check", "main.lsc"]).env("LSC_TIMINGS_LOG", "off").checked_output();
    // The log's folder is a file, so nothing can be written.
    let blocked = command(&dir, &["check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", dir.join("a-file/t.jsonl"))
        .checked_output();
    assert_eq!(blocked.status.code(), quiet.status.code());
    assert_eq!(blocked.stdout, quiet.stdout);
    assert_eq!(blocked.stderr, quiet.stderr);
}

#[test]
fn a_link_at_the_log_is_refused() {
    let dir = workspace("link");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::write(dir.join("target.txt"), "keep\n").unwrap();
    std::os::unix::fs::symlink(dir.join("target.txt"), dir.join("t.jsonl")).unwrap();
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", dir.join("t.jsonl"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(std::fs::read_to_string(dir.join("target.txt")).unwrap(), "keep\n");
}

#[test]
fn a_named_log_in_an_ordinary_folder_keeps_writing_across_rotation() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("named");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = logs.join("t.jsonl");
    for _ in 0..3 {
        let output = command(&dir, &["fmt", "--check", "main.lsc"])
            .env("LSC_TIMINGS_LOG", &log)
            .env("LSC_TIMINGS_LOG_MAX_BYTES", "10")
            .checked_output();
        assert!(output.status.success(), "{output:?}");
    }
    assert_eq!(records(&log).len(), 1);
    assert_eq!(records(&PathBuf::from(format!("{}.1", log.display()))).len(), 1);
    let mode = std::fs::metadata(&logs).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755, "the named folder's mode was changed");
}

#[test]
fn fmt_to_standard_output_and_many_files_count_every_line() {
    let dir = workspace("fmt-many");
    std::fs::create_dir_all(dir.join("many")).unwrap();
    for i in 0..300 {
        std::fs::write(dir.join(format!("many/f{i}.lsc")), HELLO).unwrap();
    }
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let logged = lsc(&dir, &["fmt", "main.lsc"]);
    let quiet = command(&dir, &["fmt", "main.lsc"]).env("LSC_TIMINGS_LOG", "off").checked_output();
    assert_eq!(logged.stdout, quiet.stdout);
    let output = lsc(&dir, &["fmt", "--check", "many"]);
    assert!(output.status.success(), "{output:?}");
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(number(&records[0], "files"), 1);
    assert_eq!(number(&records[0], "lines"), 2);
    assert_eq!(number(&records[1], "files"), 300);
    assert_eq!(number(&records[1], "lines"), 600);
}

#[test]
fn a_detached_head_is_its_commit_and_a_ref_out_of_git_is_none() {
    let dir = workspace("heads");
    fake_git(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::write(dir.join(".git/HEAD"), format!("{HEAD}\n")).unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    std::fs::write(dir.join("outside"), format!("{HEAD}\n")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: ../outside\n").unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    std::fs::write(dir.join(".git/HEAD"), format!("ref: {}\n", dir.join("outside").display())).unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    let records = records(&log_path(&dir));
    assert_eq!(text(&records[0], "head"), HEAD);
    assert!(records[1].get("head").is_none(), "{:?}", records[1]);
    assert_eq!(text(&records[1], "repo"), "lightscript");
    assert!(records[2].get("head").is_none(), "an absolute ref: {:?}", records[2]);
}

#[test]
fn the_cache_off_and_the_lsc_agent_label_are_recorded() {
    let dir = workspace("cache-off");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let output = command(&dir, &["build", "main.lsc", "-o", "main"])
        .env("LSC_BUILD_CACHE", "off")
        .env_remove("PO_AGENT")
        .env("LSC_AGENT", "agent label")
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(number(&records[0], "cache_off"), 1);
    assert_eq!(number(&records[0], "cache_misses"), 0);
    assert_eq!(text(&records[0], "lane"), "agentlabel");
}

#[test]
fn a_large_packed_refs_is_not_read() {
    let dir = workspace("big-packed");
    fake_git(&dir);
    std::fs::remove_file(dir.join(".git/refs/heads/main")).unwrap();
    let mut packed = String::new();
    for i in 0..4000 {
        packed.push_str(&format!("{i:040} refs/pull/{i}/head\n"));
    }
    packed.push_str(&format!("{HEAD} refs/heads/main\n"));
    assert!(packed.len() > 131_072);
    std::fs::write(dir.join(".git/packed-refs"), &packed).unwrap();
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    // A small one is read.
    std::fs::write(dir.join(".git/packed-refs"), format!("{HEAD} refs/heads/main\n")).unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    let records = records(&log_path(&dir));
    assert!(records[0].get("head").is_none(), "{:?}", records[0]);
    assert_eq!(text(&records[1], "head"), HEAD);
}

#[test]
fn a_usage_error_and_a_refusal_before_the_command_record_the_status_seen() {
    let dir = workspace("usage");
    let output = lsc(&dir, &["check"]);
    let refused = lsc(&dir, &["fmt", "--unstable-computed-const", "main.lsc"]);
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(number(&records[0], "exit") as i32, output.status.code().unwrap(), "{:?}", records[0]);
    assert_eq!(text(&records[1], "command"), "fmt");
    assert_eq!(number(&records[1], "exit") as i32, refused.status.code().unwrap(), "{:?}", records[1]);
}

/// A timed command's usage error, a bare `lsc check`, is its message alone
/// on stderr with status 1, as an untimed one's is
/// (tests/a2_diagnostics_log.rs, `a_usage_error_is_its_message_alone`),
/// and its record is still written, with that status: main.lsc reports it
/// (`usageReported`) after `timingsRecord`, on the timed branch too. Until
/// Nov 30 2026 it printed `Usage: usage: lsc check ...` and a trace line,
/// `  at checkTool (check_tool.lsc:<line>)`. A line before it, such as the
/// load warning on a busy host, may come.
#[test]
fn a_timed_usage_error_is_its_message_alone_and_still_recorded() {
    let dir = workspace("usage-alone");
    let output = lsc(&dir, &["check"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.lines().last().is_some_and(|l| l.starts_with("usage: lsc check ")), "{said}");
    assert!(!said.contains("Usage: ") && !said.contains("  at "), "{said}");
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(text(&records[0], "command"), "check");
    assert_eq!(number(&records[0], "exit"), 1, "{:?}", records[0]);
}

#[test]
fn a_fifo_or_a_huge_file_in_git_is_not_read() {
    let dir = workspace("fifo");
    fake_git(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::remove_file(dir.join(".git/HEAD")).unwrap();
    let made = Command::new("mkfifo").arg(dir.join(".git/HEAD")).checked_status();
    assert!(made.success());
    // A FIFO HEAD would hang a read: the command must still end.
    let output = output_within(command(&dir, &["fmt", "--check", "main.lsc"]), "fmt with a FIFO HEAD");
    assert!(output.status.success(), "{output:?}");
    std::fs::remove_file(dir.join(".git/HEAD")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let mut huge = String::from("[remote \"origin\"]\n\turl = https://h/org/lightscript.git\n");
    while huge.len() <= 65_536 {
        huge.push_str("# padding padding padding padding padding padding padding\n");
    }
    std::fs::write(dir.join(".git/config"), huge).unwrap();
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    assert!(records[0].get("head").is_none(), "{:?}", records[0]);
    assert!(records[1].get("repo").is_none(), "{:?}", records[1]);
    assert_eq!(text(&records[1], "head"), HEAD);
}

#[test]
fn writers_at_the_limit_at_once_rotate_once() {
    let dir = workspace("concurrent");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let state = dir.join("state/lightscript");
    std::fs::create_dir_all(&state).unwrap();
    let full =
        "{\"v\":1,\"time\":1,\"source\":\"lsc\",\"command\":\"fmt\",\"wall_ms\":1,\"exit\":0}\n".repeat(100);
    std::fs::write(state.join("timings.jsonl"), &full).unwrap();
    // Use a 0700 default directory and a 0600 log for this fixture.
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(state.join("timings.jsonl"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    // Eight records (about 300 bytes each) fit under the limit, so one
    // rotation, of the full log, is the only right one.
    let limit = full.len().to_string();
    let children: Vec<_> = (0..8)
        .map(|_| {
            command(&dir, &["fmt", "--check", "main.lsc"])
                .env("LSC_TIMINGS_LOG_MAX_BYTES", &limit)
                .spawn()
                .unwrap()
        })
        .collect();
    waited_all(children);
    let archived = std::fs::read_to_string(state.join("timings.jsonl.1")).unwrap();
    assert_eq!(archived, full, "the full log was rotated over");
    assert_eq!(records(&log_path(&dir)).len(), 8);
}

#[test]
fn a_run_with_its_cache_off_and_a_failed_build_record_their_cache_answer() {
    let dir = workspace("run-cache");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let output = command(&dir, &["run", "main.lsc"]).env("LSC_RUN_CACHE", "off").checked_output();
    assert!(output.status.success(), "{output:?}");
    std::fs::write(dir.join("bad.lsc"), "fn main[log]():\n  log(nope)\n").unwrap();
    let failed = lsc(&dir, &["build", "bad.lsc", "-o", "bad"]);
    assert!(!failed.status.success());
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(number(&records[0], "cache_off"), 1, "{:?}", records[0]);
    assert_eq!(number(&records[1], "cache_misses"), 1, "{:?}", records[1]);
    assert_eq!(number(&records[1], "exit"), 1);
}

#[test]
fn a_last_line_with_no_line_break_counts_and_unread_files_do_not() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("unterminated");
    let bare = "fn main[log]():\n  log(\"hi\")";
    std::fs::write(dir.join("main.lsc"), bare).unwrap();
    std::fs::create_dir_all(dir.join("two")).unwrap();
    std::fs::write(dir.join("two/a.lsc"), bare).unwrap();
    std::fs::write(dir.join("two/b.lsc"), HELLO).unwrap();
    std::fs::write(dir.join("two/c.lsc"), HELLO).unwrap();
    std::fs::set_permissions(dir.join("two/c.lsc"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let _ = lsc(&dir, &["check", "main.lsc"]);
    let _ = lsc(&dir, &["fmt", "main.lsc"]);
    // c.lsc cannot be read: it is no file read.
    let _ = lsc(&dir, &["fmt", "--check", "two"]);
    // `--dep` is refused before any read.
    let _ = lsc(&dir, &["fmt", "--dep", "x=y", "two/a.lsc"]);
    std::fs::set_permissions(dir.join("two/c.lsc"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 4, "{records:?}");
    for r in &records[0..2] {
        assert_eq!(number(r, "files"), 1, "{r:?}");
        assert_eq!(number(r, "lines"), 2, "{r:?}");
    }
    // Root reads the 0o000 file, so this half needs another user.
    if !running_as_root() {
        assert_eq!(number(&records[2], "files"), 2, "{:?}", records[2]);
        assert_eq!(number(&records[2], "lines"), 4, "{:?}", records[2]);
    }
    assert!(records[3].get("files").is_none(), "{:?}", records[3]);
}

#[test]
fn check_and_build_count_a_program_of_modules_alike() {
    let dir = workspace("modules");
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hi\"\n").unwrap();
    std::fs::write(dir.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n").unwrap();
    assert!(lsc(&dir, &["check", "main.lsc"]).status.success());
    assert!(lsc(&dir, &["build", "main.lsc", "-o", "main"]).status.success());
    let mut more = String::from("pub fn greeting() -> str:\n  \"hi\"\n");
    for i in 0..7 {
        more.push_str(&format!("// line {i}\n"));
    }
    std::fs::write(dir.join("util/util.lsc"), &more).unwrap();
    assert!(lsc(&dir, &["check", "main.lsc"]).status.success());
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 3, "{records:?}");
    assert_eq!(number(&records[0], "files"), number(&records[1], "files"), "{records:?}");
    assert_eq!(number(&records[0], "lines"), number(&records[1], "lines"), "{records:?}");
    assert!(number(&records[0], "files") >= 2, "{records:?}");
    // Seven more lines in the imported module.
    assert_eq!(number(&records[2], "lines"), number(&records[0], "lines") + 7, "{records:?}");
}

#[test]
fn a_named_log_takes_each_write_at_its_end() {
    let dir = workspace("named-twice");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let log = dir.join("named/t.jsonl");
    for _ in 0..2 {
        let output =
            command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", &log).checked_output();
        assert!(output.status.success(), "{output:?}");
    }
    assert_eq!(records(&log).len(), 2);
}

#[test]
fn a_run_records_a_miss_then_a_hit() {
    let dir = workspace("run-hit");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    for _ in 0..2 {
        assert!(lsc(&dir, &["run", "main.lsc"]).status.success());
    }
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(
        (number(&records[0], "cache_misses"), number(&records[0], "cache_hits")),
        (1, 0),
        "{:?}",
        records[0]
    );
    assert_eq!(
        (number(&records[1], "cache_misses"), number(&records[1], "cache_hits")),
        (0, 1),
        "{:?}",
        records[1]
    );
}

#[test]
fn each_way_a_cache_is_off_is_recorded() {
    let dir = workspace("caches-off");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    // The build cache's lookup skipped by each mode, and the run cache off
    // by its own switch and by a build cache mode (`runCacheModesOff`).
    let cases: [(&str, &[&str]); 4] = [
        ("LSC_LINK_CACHE", &["build", "main.lsc", "-o", "main"]),
        ("LSC_LOWER_CACHE", &["build", "main.lsc", "-o", "main"]),
        ("LSC_RUN_CACHE", &["run", "main.lsc"]),
        ("LSC_LINK_CACHE", &["run", "main.lsc"]),
    ];
    for (variable, args) in cases {
        let output = command(&dir, args).env(variable, "off").checked_output();
        assert!(output.status.success(), "{variable} {args:?}: {output:?}");
    }
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 4, "{records:?}");
    for r in &records {
        assert_eq!(number(r, "cache_off"), 1, "{r:?}");
    }
}

/// Set the file or directory's modification time to the requested number
/// of seconds in the past.
fn age(path: &Path, seconds: u64) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    std::fs::File::open(path).unwrap().set_modified(then).unwrap();
}

#[test]
fn a_run_from_its_manifest_records_a_hit() {
    let dir = workspace("manifest-hit");
    // The sources sit in a folder of their own, apart from the state and
    // cache folders the runs write, since a manifest leaves out a file or
    // folder changed within 2 s of the load (run_manifest.lsc); and they
    // are made older first.
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("main.lsc"), HELLO).unwrap();
    age(&src.join("main.lsc"), 30);
    age(&src, 30);
    let mut last = None;
    for _ in 0..3 {
        let output = command(&src, &["run", "main.lsc"])
            .env("HOME", dir.join("home"))
            .env("XDG_STATE_HOME", dir.join("state"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("LSC_RUN_CACHE_LOG", "2")
            .checked_output();
        assert!(output.status.success(), "{output:?}");
        last = Some(output);
    }
    let stderr = String::from_utf8_lossy(&last.unwrap().stderr).into_owned();
    assert!(stderr.contains("manifest hit"), "{stderr}");
    let records = records(&log_path(&dir));
    assert_eq!(number(&records[2], "cache_hits"), 1, "{:?}", records[2]);
}

#[test]
fn a_build_hit_that_copies_its_program_and_one_from_the_run_cache_are_recorded() {
    let dir = workspace("build-hits");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    // A kept program copied to an output that is gone.
    assert!(lsc(&dir, &["build", "main.lsc", "-o", "main"]).status.success());
    std::fs::remove_file(dir.join("main")).unwrap();
    assert!(lsc(&dir, &["build", "main.lsc", "-o", "main"]).status.success());
    // A build of what `lsc run` kept.
    std::fs::write(dir.join("other.lsc"), "fn main[log]():\n  log(\"other\")\n").unwrap();
    assert!(lsc(&dir, &["run", "other.lsc"]).status.success());
    assert!(lsc(&dir, &["build", "other.lsc", "-o", "other"]).status.success());
    let records = records(&log_path(&dir));
    assert_eq!(records.len(), 4, "{records:?}");
    assert_eq!(number(&records[1], "cache_hits"), 1, "{:?}", records[1]);
    assert_eq!(number(&records[3], "cache_hits"), 1, "{:?}", records[3]);
}

#[test]
fn an_empty_hand_off_variable_writes_a_normal_record() {
    let dir = workspace("empty-handoff");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let output =
        command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_MEASURES", "").checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(records(&log_path(&dir)).len(), 1);
}

#[test]
fn a_fifo_at_a_named_log_is_refused_without_waiting() {
    let dir = workspace("named-fifo");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::create_dir_all(dir.join("named")).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join("named"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let fifo = dir.join("named/t.jsonl");
    assert!(Command::new("mkfifo").arg(&fifo).checked_status().success());
    // No reader opens the FIFO: an open for writing would wait for ever.
    let mut cmd = command(&dir, &["fmt", "--check", "main.lsc"]);
    cmd.env("LSC_TIMINGS_LOG", &fifo);
    let output = output_within(cmd, "fmt with a FIFO at its named log");
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn default_and_named_writers_of_one_log_keep_every_record() {
    let dir = workspace("mixed");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    // Make the default log, then write it from both routes at once.
    assert!(lsc(&dir, &["fmt", "--check", "main.lsc"]).status.success());
    let log = log_path(&dir);
    let children: Vec<_> = (0..12)
        .map(|i| {
            let mut cmd = command(&dir, &["fmt", "--check", "main.lsc"]);
            if i % 2 == 0 {
                cmd.env("LSC_TIMINGS_LOG", &log);
            }
            cmd.spawn().unwrap()
        })
        .collect();
    waited_all(children);
    // `records` parses every line, so an overwritten one fails here.
    assert_eq!(records(&log).len(), 13);
}

/// Waits for every one of `children`, lsc runs started side by side, and
/// then fails the test if any did not succeed: first, with
/// `cpu_limit::FAULT_MARKER`'s line, if a fault signal killed one
/// (`cpu_limit::fault_line`), so our CI keeps the crash failed. Every
/// child is reaped before any check, so none is left running.
fn waited_all(children: Vec<Child>) {
    let program = std::ffi::OsStr::new(lsc_test_compiler::path());
    let statuses: Vec<_> = children.into_iter().map(|mut child| child.wait().unwrap()).collect();
    for status in &statuses {
        if let Some(line) = cpu_limit::fault_line(program, status) {
            panic!("{line}");
        }
    }
    for status in &statuses {
        assert!(status.success(), "{status}");
    }
}

/// `cmd`'s output, or a failure naming `what` if it has not ended within
/// 30 s: the child, this test's own, is killed and reaped first. A child a
/// fault signal killed fails the test with `cpu_limit::FAULT_MARKER`'s
/// line (`cpu_limit::check_fault`, `cpu_limit::fault_line`), whether it
/// ended in time or was reaped after the kill.
fn output_within(mut cmd: Command, what: &str) -> Output {
    use std::process::Stdio;
    let program = cmd.get_program().to_owned();
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if child.try_wait().unwrap().is_some() {
            let output = child.wait_with_output().unwrap();
            cpu_limit::check_fault(&program, &output);
            return output;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            if let Ok(status) = child.wait()
                && let Some(line) = cpu_limit::fault_line(&program, &status)
            {
                panic!("{line}\n{what} did not end within 30 s");
            }
            panic!("{what} did not end within 30 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn a_relative_named_log_makes_its_missing_folders() {
    let dir = workspace("relative");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    // An empty or `.` part names the folder already held, on the first
    // invocation, when every folder is still missing.
    for (log, made) in [
        ("logs/t.jsonl", "logs/t.jsonl"),
        ("a/b/t.jsonl", "a/b/t.jsonl"),
        ("c//d/t.jsonl", "c/d/t.jsonl"),
        ("e/./f/t.jsonl", "e/f/t.jsonl"),
    ] {
        let output =
            command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", log).checked_output();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(records(&dir.join(made)).len(), 1, "{log}");
    }
    // The default path, its state home spelled with `//` and `/./`.
    let home = format!("{}/s//t/./u", dir.display());
    let output = command(&dir, &["fmt", "--check", "main.lsc"]).env("XDG_STATE_HOME", &home).checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(records(&dir.join("s/t/u/lightscript/timings.jsonl")).len(), 1);
}

#[test]
fn a_log_path_that_is_not_utf8_writes_nowhere() {
    use std::os::unix::ffi::OsStringExt;
    let dir = workspace("lossy");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::create_dir_all(dir.join("target")).unwrap();
    // The path's U+FFFD spelling names a link to a real folder.
    std::os::unix::fs::symlink(dir.join("target"), dir.join("\u{FFFD}")).unwrap();
    let mut raw = dir.as_os_str().to_os_string().into_vec();
    raw.extend_from_slice(b"/\xff/t.jsonl");
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", std::ffi::OsString::from_vec(raw))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(std::fs::read_dir(dir.join("target")).unwrap().count(), 0, "the link's target got a log");
}

#[test]
fn the_held_folder_is_the_one_checked_whatever_is_above_it() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("above");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    // Folders above the log's own that others may write, 70 levels up and
    // just above. The log's own directory is created through a held parent
    // and checked before writing, so the record goes in.
    let top = dir.join("top");
    let mut deep = top.clone();
    for i in 0..70 {
        deep = deep.join(format!("d{i}"));
    }
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::set_permissions(&top, std::fs::Permissions::from_mode(0o777)).unwrap();
    std::fs::set_permissions(&deep, std::fs::Permissions::from_mode(0o777)).unwrap();
    let log = deep.join("logs/t.jsonl");
    let output = command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", &log).checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(records(&log).len(), 1);
    assert_eq!(std::fs::metadata(deep.join("logs")).unwrap().permissions().mode() & 0o777, 0o700);
    // On Linux with procfs mounted, as a non-root user: /proc is root's, so
    // no record is written there and the destination must remain absent. A
    // non-root user could not create the file there anyway, so this does
    // not pin the owner check, which needs a second uid.
    if cfg!(target_os = "linux") && Path::new("/proc/self").is_dir() && !running_as_root() {
        let output = command(&dir, &["fmt", "--check", "main.lsc"])
            .env("LSC_TIMINGS_LOG", "/proc/lsc-timings-test.jsonl")
            .checked_output();
        assert!(output.status.success(), "{output:?}");
        assert!(!Path::new("/proc/lsc-timings-test.jsonl").exists());
    }
}

#[test]
fn a_planted_link_cannot_widen_an_outside_folder() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("planted");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o700)).unwrap();
    // The log's folder is a link to the outside folder: the folder is
    // opened with its last name not followed, so the link is refused.
    std::os::unix::fs::symlink(&outside, dir.join("logs")).unwrap();
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", dir.join("logs/t.jsonl"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert_eq!(std::fs::metadata(&outside).unwrap().permissions().mode() & 0o777, 0o700);
}

/// Whether this process's effective UID is zero, queried with id -u.
/// A failed query fails the test rather than guessing.
fn running_as_root() -> bool {
    let out = Command::new("id").arg("-u").checked_output();
    assert!(out.status.success(), "id -u failed: {out:?}");
    let uid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(!uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()), "id -u printed {uid:?}");
    uid == "0"
}

#[test]
fn a_folder_or_log_others_could_reach_gets_no_record_and_is_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("wide");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    // The default folder wider than 0700, with and without a log in it,
    // and a log others could read in a 0700 default folder.
    for (name, folder_mode, log_mode) in
        [("open-folder", 0o755, None), ("open-full", 0o777, Some(0o600)), ("open-log", 0o700, Some(0o644))]
    {
        let state = dir.join(name).join("lightscript");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        if let Some(m) = log_mode {
            std::fs::write(state.join("timings.jsonl"), "x".repeat(64)).unwrap();
            std::fs::set_permissions(state.join("timings.jsonl"), std::fs::Permissions::from_mode(m))
                .unwrap();
        }
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(folder_mode)).unwrap();
        let output = command(&dir, &["fmt", "--check", "main.lsc"])
            .env("XDG_STATE_HOME", dir.join(name))
            .env("LSC_TIMINGS_LOG_MAX_BYTES", "10")
            .checked_output();
        assert!(output.status.success(), "{name}: {output:?}");
        assert_eq!(mode(&state), folder_mode, "{name}: the folder's mode was changed");
        if let Some(m) = log_mode {
            assert_eq!(
                std::fs::read_to_string(state.join("timings.jsonl")).unwrap(),
                "x".repeat(64),
                "{name}"
            );
            assert_eq!(mode(&state.join("timings.jsonl")), m, "{name}");
        } else {
            assert!(!state.join("timings.jsonl").exists(), "{name}");
        }
        assert!(!state.join("timings.jsonl.1").exists(), "{name}: rotated");
    }
    // A named folder its group may write: no record.
    let grouped = dir.join("grouped");
    std::fs::create_dir_all(&grouped).unwrap();
    std::fs::set_permissions(&grouped, std::fs::Permissions::from_mode(0o775)).unwrap();
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", grouped.join("t.jsonl"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert!(!grouped.join("t.jsonl").exists());
    // A named folder others may write.
    let shared = dir.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o777)).unwrap();
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", shared.join("t.jsonl"))
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert!(!shared.join("t.jsonl").exists());
}

#[test]
fn new_folders_and_logs_are_made_private_through_their_handles() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("made");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let log = dir.join("a/b/c/t.jsonl");
    let output = command(&dir, &["fmt", "--check", "main.lsc"]).env("LSC_TIMINGS_LOG", &log).checked_output();
    assert!(output.status.success(), "{output:?}");
    for folder in ["a", "a/b", "a/b/c"] {
        assert_eq!(
            std::fs::metadata(dir.join(folder)).unwrap().permissions().mode() & 0o777,
            0o700,
            "{folder}"
        );
    }
    assert_eq!(std::fs::metadata(&log).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(records(&log).len(), 1);
}

#[test]
fn a_limit_of_zero_still_writes_every_record() {
    let dir = workspace("zero");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let log = log_path(&dir);
    for _ in 0..3 {
        let output = command(&dir, &["fmt", "--check", "main.lsc"])
            .env("LSC_TIMINGS_LOG_MAX_BYTES", "0")
            .checked_output();
        assert!(output.status.success(), "{output:?}");
    }
    // Each record rotates the one before it to `.1` and starts an empty
    // log, which takes it.
    assert_eq!(records(&log).len(), 1);
    assert_eq!(records(&PathBuf::from(format!("{}.1", log.display()))).len(), 1);
}

#[test]
fn a_link_at_the_archive_stops_the_rotation_and_is_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("archive-link");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = logs.join("t.jsonl");
    std::fs::write(&log, "x".repeat(64)).unwrap();
    std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::write(dir.join("target.txt"), "keep\n").unwrap();
    let archive = logs.join("t.jsonl.1");
    std::os::unix::fs::symlink(dir.join("target.txt"), &archive).unwrap();
    let output = command(&dir, &["fmt", "--check", "main.lsc"])
        .env("LSC_TIMINGS_LOG", &log)
        .env("LSC_TIMINGS_LOG_MAX_BYTES", "10")
        .checked_output();
    assert!(output.status.success(), "{output:?}");
    assert!(std::fs::symlink_metadata(&archive).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(dir.join("target.txt")).unwrap(), "keep\n");
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "x".repeat(64), "no rotation, no record");
}
