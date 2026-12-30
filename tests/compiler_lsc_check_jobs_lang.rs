//! lsc's body check in parallel jobs (compiler/lsc/check_cache.lsc,
//! `LSC_CHECK_JOBS`): the language tests of the whole-state comparison.
//! The check-jobs corpus test holds the same comparison on a corpus of
//! every program in the repository (its part 1), with the machinery that
//! shards it and skips programs on main; this file holds parts 2 to 6, which
//! use nothing of that machinery. What both files use is in
//! tests/support/check_jobs.rs.
//!
//! With `LSC_CHECK_JOBS` above 1, each run of the body loop from the first
//! the check cache misses is checked as a job from the loop's start and
//! merged at its turn, or checked again serially. `LSC_CHECK_CACHE=verify`
//! also checks every function in the loop, one after another, and fails
//! the check where the whole state after the loop differs byte for byte
//! (the typer's tables, `Env` with its types and its eight caches in
//! order, the held capabilities, and the program's nodes and names), or
//! where a run, or the loop's last function, fails one way and not the
//! other or with another error (`checkStatesDiffer`, `csOutcomesDiffer`).
//! Each check here starts with an empty cache of its own, so its jobs start
//! at the loop's first run.
//!
//! The parts keep the numbers they have in the corpus test;
//! part 1 is there.
//!
//! 2. lsc itself (compiler/lsc), and the program that runs its tests,
//!    pass the same comparison.
//! 3. The programs of tests/check_jobs, built under verify at 2, 4 and 16
//!    jobs, give the executable that a build with the build cache off
//!    gives, byte for byte, and print what it prints; one it refuses, it
//!    refuses alike.
//! 4. Unions and aliases written differently in two modules: tests/check_jobs/unions writes the
//!    union `String | int` in one module and `int | String` in the next,
//!    and tests/check_jobs/aliases writes `List<List<Hen>>` through an
//!    alias in one module and by its own name in another. A type's text is
//!    a function of its key (an alias prints its target's text, and a
//!    union's parts print in a fixed order), so these merge every run.
//!    tests/check_jobs/unions-refused adds a third module whose error
//!    prints the type, so a merge that took another text would print
//!    otherwise (part 1).
//! 5. tests/check_jobs/values has struct fields of maps, sets and floats,
//!    whose `==` ignores order or rounds: the field cache's entries for
//!    them, made in several runs' jobs, merge, since the merge compares
//!    them by their encoding.
//! 6. tests/check_jobs/misses reads a generic struct's fields in two runs,
//!    so the later run's job misses the field cache's entry that the
//!    earlier run wrote, and the miss makes the fields' types again, and a
//!    third run writes those types by their names (check 1.2, end to end).
//!    The other programs there aim at the merge's other rules: an error in
//!    a later run with a run after it (rejected-late), tasks started in
//!    the first run and in a closure (task-early, task-closure, the started-task guess), a detached process (detached, `detached_starts`) and a
//!    generic test of a type parameter (generic-tests).
//!    tests/check_jobs/unquiet warns in its middle run, so the merge checks
//!    it again for check 1.3.
//!
//! Which test fails when one of the merge's checks is taken out (each a
//! build of lsc without it, on the gate's repository programs at 4 jobs,
//! and `lsc test compiler/lsc`): the started-task check, with the
//! guess forced either way, fails verify here; check 1.1, check 1.2, a key
//! an earlier run wrote, a tracked read, check 1.3 and a failed job fail
//! compiler/lsc/check_cache.test.lsc. No valid program reaches the first
//! four, and the merge checks the last two again for another reason too: a
//! job that fails is unclean, and a loud one writes no delta to read back.
//!
//! 7. `lsc build` with no cache home, or with the build cache off, has no
//!    store and still checks in jobs, and lowers each module's runs as a
//!    job of its own (compiler/lsc/lower_cache.lsc, `runsWithoutStore`):
//!    the programs of tests/check_jobs give the bytes and messages of the
//!    earlier build, which `LSC_CHECK_JOBS=1` and `LSC_LOWER_CACHE=off`
//!    give back each for its part, and write nothing to any cache folder.

#[path = "support/check_jobs.rs"]
mod check_jobs_common;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use check_jobs_common::{
    CHECK_LIMIT, Candidate, Counts, JOBS, LSC_LIMIT, check_env, check_failures, differences, gate, jobs_line,
    lsc_in, merged_in, printed, root, scratch, text,
};
use shared_lsc::{cpu_limit, lsc};

/// The programs of tests/check_jobs, each a directory with its main.lsc.
fn check_jobs_programs() -> Vec<String> {
    let mut programs: Vec<String> = std::fs::read_dir(root().join("tests/check_jobs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("main.lsc").is_file())
        .map(|path| format!("tests/check_jobs/{}/main.lsc", path.file_name().unwrap().to_str().unwrap()))
        .collect();
    programs.sort();
    assert!(programs.len() >= 3, "tests/check_jobs holds {programs:?}");
    programs
}

/// lsc run in the repository with `args`, with no stdin, an empty cache in
/// `cache`, and the check cache's switches cleared: `way` is a job count,
/// checked under `verify`, or `off`, the build cache off. With `log`, the
/// caches log (`LSC_BUILD_CACHE_LOG=1`).
fn lsc_with(args: &[&str], cache: &Path, way: &str, log: bool, limit: Duration) -> Output {
    lsc_in(&root(), args, cache, way, log, limit)
}

/// Part 2: lsc itself, and the program that runs its tests. The gate's
/// only: the largest program here, whose checks under verify would cost
/// the suite more than the rest of it.
#[test]
fn lsc_checked_as_jobs_matches() {
    if !gate() {
        eprintln!("lsc: the gate's only (LSC_Q3_GATE=1), so nothing is checked");
        return;
    }
    let directory = scratch("lsc");
    let counts = Counts::default();
    let mut failures = Vec::new();
    for flag in ["--dev", "--tests"] {
        let candidate = Candidate { flag, path: "compiler/lsc".to_string() };
        failures.extend(check_failures(&root(), &candidate, &directory, LSC_LIMIT, &counts, "verify"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    eprintln!("lsc: {}", counts.shown());
    assert!(counts.merged() > 0, "lsc merged no run: {}", counts.shown());
}

/// Part 3: each program of tests/check_jobs built at 2, 4 and 16 jobs
/// under verify gives the bytes a build with the cache off gives, and one
/// that a build with the cache off refuses, it refuses alike.
#[test]
fn check_jobs_programs_build_as_without_jobs() {
    let directory = scratch("builds");
    let mut failures = Vec::new();
    // Each program under one file name, in a folder for each way: a macOS
    // program's signature names its file, as Apple's linker's does.
    for way in JOBS.iter().skip(1).chain(["off"].iter()) {
        std::fs::create_dir_all(directory.join(format!("jobs-{way}"))).unwrap();
    }
    for (index, path) in check_jobs_programs().iter().enumerate() {
        let off_exe = directory.join(format!("jobs-off/p{index}"));
        let off = lsc_with(
            &["build", path, "-o", off_exe.to_str().unwrap()],
            &directory.join("cache-off"),
            "off",
            false,
            CHECK_LIMIT,
        );
        for jobs in &JOBS[1..] {
            let exe = directory.join(format!("jobs-{jobs}/p{index}"));
            let built = lsc_with(
                &["build", path, "-o", exe.to_str().unwrap()],
                &directory.join(format!("cache-{jobs}")),
                jobs,
                true,
                CHECK_LIMIT,
            );
            for difference in differences(&built, &off) {
                failures.push(format!("{path} built at {jobs} jobs: {difference}"));
            }
            if !off.status.success() {
                continue;
            }
            if built.status.success() && std::fs::read(&exe).unwrap() != std::fs::read(&off_exe).unwrap() {
                failures.push(format!("{path} built at {jobs} jobs gives other bytes"));
            }
            let line = jobs_line(&built);
            if merged_in(line.split_once(" merged, ").map_or("", |(before, _)| before)) == 0 {
                failures.push(format!("{path} at {jobs} jobs merged nothing: {}", text(&built.stderr)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Part 4: the programs that write one type two ways merge every run, at
/// each job count above 1: a type's text is a function of its key, so no
/// job's type differs from the merged one in its text.
#[test]
fn a_type_written_two_ways_merges() {
    let directory = scratch("texts");
    for path in ["tests/check_jobs/unions/main.lsc", "tests/check_jobs/aliases/main.lsc"] {
        for jobs in &JOBS[1..] {
            let checked =
                lsc_with(&["check", "--dev", path], &directory.join("cache"), jobs, true, CHECK_LIMIT);
            assert!(checked.status.success(), "{path}: {}", text(&checked.stderr));
            let line = jobs_line(&checked);
            assert!(
                line.contains(" merged, 0 checked again"),
                "{path} at {jobs} jobs: a run was checked again: {line:?}\n{}",
                text(&checked.stderr)
            );
        }
    }
}

/// `lsc check` and `lsc fix --check` of
/// tests/check_jobs/held-apart and env-apart, with jobs and no store
/// (`LSC_CHECK_CACHE=off`; `lsc fix`'s checks never have one) and with
/// jobs and the store, print what the serial loop prints
/// (`LSC_CHECK_JOBS=1`): each function whose first error is a held
/// capability, or a fix's `env.get`, kept apart and named, in the serial
/// order, with the same exit code. A check with jobs and no store leaves
/// its cache home empty and the working folder as it was.
#[test]
fn kept_apart_errors_match_the_serial_loop_with_jobs() {
    let directory = scratch("kept-apart");
    // Run in a private empty working folder so the check that `lsc check` and
    // `lsc fix --check` do not mutate their working folder never races with
    // parallel tests touching the shared checkout root.
    let cwd = directory.join("cwd");
    std::fs::create_dir_all(&cwd).unwrap();
    let before = top_names(&cwd);
    let mut failures = Vec::new();
    let held_path = root().join("tests/check_jobs/held-apart/main.lsc");
    let env_path = root().join("tests/check_jobs/env-apart/main.lsc");
    let held = held_path.to_str().unwrap();
    let env_program = env_path.to_str().unwrap();
    for program in [held, env_program] {
        for args in [vec!["check", program], vec!["fix", "--check", program]] {
            let serial = lsc_kept_in(&cwd, &args, &directory.join("serial"), "1", "off", false);
            for (jobs, mode) in [("4", "off"), ("16", "off"), ("4", "on")] {
                let cache = directory.join(format!("jobs-{jobs}-{mode}"));
                let out = lsc_kept_in(&cwd, &args, &cache, jobs, mode, false);
                if out.status.code() != serial.status.code()
                    || out.stdout != serial.stdout
                    || out.stderr != serial.stderr
                {
                    failures.push(format!(
                        "lsc {args:?} at {jobs} jobs, cache {mode}, differs from the serial loop:\n{}\nserial:\n{}",
                        printed(&out),
                        printed(&serial)
                    ));
                }
                if mode == "off" && std::fs::read_dir(&cache).map(|mut d| d.next().is_some()).unwrap_or(false)
                {
                    failures
                        .push(format!("lsc {args:?} at {jobs} jobs with no store wrote into its cache home"));
                }
            }
            if args[0] == "check" && program.contains("held-apart") {
                let listed = text(&serial.stderr).matches("does not hold it").count()
                    + text(&serial.stdout).matches("does not hold it").count();
                if listed != 3 {
                    failures.push(format!(
                        "the serial check of {program} names {listed} held functions, not 3:\n{}",
                        printed(&serial)
                    ));
                }
            }
        }
    }
    // A check that returns its kept-apart errors writes no `check jobs:`
    // summary, so the queued runs its drains took are counted in a line of
    // their own. The count can be 0, so this shows the drains are
    // counted into a line, not that runs were dropped.
    let kept_log = lsc_kept_in(&cwd, &["check", held], &directory.join("kept-log"), "4", "on", true);
    let said = text(&kept_log.stderr);
    if !said
        .lines()
        .any(|line| line.contains(": check kept apart: ") && line.ends_with(" queued runs not started"))
    {
        failures.push(format!(
            "held-apart at 4 jobs: no `check kept apart: N queued runs not started` line:\n{said}"
        ));
    }
    // A refused check is checked once: the second,
    // serial check, under `verify` alone, writes its cache-log line.
    for (mode, want) in [("off", 0), ("on", 0), ("verify", 1)] {
        let out =
            lsc_kept_in(&cwd, &["check", held], &directory.join(format!("log-{mode}")), "4", mode, true);
        let again = text(&out.stderr).matches("check refused: checked again serially").count();
        if again != want {
            failures.push(format!(
                "lsc check {held} at 4 jobs, cache {mode}: {again} second checks, not {want}:\n{}",
                printed(&out)
            ));
        }
    }
    let after = top_names(&cwd);
    if before != after {
        failures.push(format!("the checks changed the working folder: {before:?} -> {after:?}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `lsc build` with no cache home, as a sandboxed build action runs it
/// (no `HOME` and no `XDG_CACHE_HOME`), has no store, and still checks in
/// jobs and lowers each module's runs as a job of its own: at 4 jobs under
/// verify its `check jobs:` line names 4 workers and merges runs, and its
/// log says it lowered without a store. Each kill switch takes back its
/// part alone: `LSC_CHECK_JOBS=1` leaves no `check jobs:` line, and
/// `LSC_LOWER_CACHE=off` lowers in jobs of equal size, with no such log
/// line. Each program of tests/check_jobs built with both switches (the
/// earlier build), with neither, with each, and with an empty cache home,
/// gives the same executable byte for byte, prints the same and ends
/// alike. A build with a cache home and the build cache off
/// (`LSC_BUILD_CACHE=off`) checks and lowers that way too and writes
/// nothing into the home, and a build with no home leaves its temporary
/// folder empty.
#[test]
fn a_build_with_no_cache_home_checks_and_lowers_in_jobs() {
    let directory = scratch("no-home");
    let mut failures = Vec::new();
    // Each way's executables under one file name in a folder of its own: a
    // macOS program's signature names its file.
    let ways = ["serial", "jobs", "check-serial", "lower-off", "store", "off"];
    for way in ways {
        std::fs::create_dir_all(directory.join(format!("exe-{way}"))).unwrap();
    }
    // Whether a way checks in jobs, and whether it lowers without a store.
    let switched = |way: &str| -> (bool, bool) {
        match way {
            "serial" => (false, false),
            "check-serial" => (false, true),
            "lower-off" => (true, false),
            _ => (true, true),
        }
    };
    let unstored = |out: &Output| text(&out.stderr).contains("lsc build: lowering without a store: ");
    for (index, path) in check_jobs_programs().iter().enumerate() {
        let build = |way: &str| -> Output {
            let exe = directory.join(format!("exe-{way}/p{index}"));
            let args = ["build", path.as_str(), "-o", exe.to_str().unwrap()];
            let cache = directory.join(format!("cache-{way}"));
            let _ = std::fs::remove_dir_all(&cache);
            std::fs::create_dir_all(&cache).unwrap();
            let (checks, lowers) = switched(way);
            let (jobs, mode) = match way {
                "store" | "off" => ("4", "on"),
                _ if checks => ("4", "verify"),
                _ => ("1", "off"),
            };
            let mut command = kept_command(&args, &cache, jobs, mode, way != "store");
            if way == "off" {
                command.env("LSC_BUILD_CACHE", "off");
            } else if way != "store" {
                command.env_remove("HOME").env_remove("XDG_CACHE_HOME");
            }
            if !lowers {
                command.env("LSC_LOWER_CACHE", "off");
            }
            cpu_limit::run_group(&mut command, CHECK_LIMIT)
                .unwrap_or_else(|error| panic!("lsc {args:?} ({way}) {error}"))
        };
        let serial = build("serial");
        let serial_exe = std::fs::read(directory.join(format!("exe-serial/p{index}"))).ok();
        for way in ways {
            let out = if way == "serial" { serial.clone() } else { build(way) };
            if way != "serial"
                && (out.status.code() != serial.status.code()
                    || out.stdout != serial.stdout
                    || printed(&out) != printed(&serial))
            {
                failures.push(format!(
                    "{path} built {way} differs from the earlier build with no cache home:\n{}\nserial:\n{}",
                    printed(&out),
                    printed(&serial)
                ));
            }
            if way == "off" && std::fs::read_dir(directory.join("cache-off")).unwrap().next().is_some() {
                failures.push(format!("{path} built with the build cache off wrote into its cache home"));
            }
            if !serial.status.success() {
                continue;
            }
            let exe = std::fs::read(directory.join(format!("exe-{way}/p{index}"))).ok();
            if exe.is_none() || exe != serial_exe {
                failures.push(format!("{path} built {way} gives other bytes than the earlier build"));
            }
            if way == "store" {
                continue;
            }
            let (checks, lowers) = switched(way);
            let line = jobs_line(&out);
            let merged = line.contains(" by 4 workers")
                && merged_in(line.split_once(" merged, ").map_or("", |(before, _)| before)) > 0;
            if checks && !merged {
                failures.push(format!("{path} built {way} at 4 jobs merged no run: {}", text(&out.stderr)));
            }
            if !checks && !line.is_empty() {
                failures.push(format!("{path} built {way} with LSC_CHECK_JOBS=1 checked in jobs: {line}"));
            }
            if unstored(&out) != lowers {
                let said = if lowers {
                    "did not lower a store's runs"
                } else {
                    "lowered without a store under LSC_LOWER_CACHE=off"
                };
                failures.push(format!("{path} built {way} {said}: {}", text(&out.stderr)));
            }
        }
        for way in ["serial", "jobs", "check-serial", "lower-off"] {
            let tmp = directory.join(format!("cache-{way}-tmp"));
            if std::fs::read_dir(&tmp).unwrap().next().is_some() {
                failures
                    .push(format!("{path} built {way} with no cache home left files in {}", tmp.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `lsc build` with no store checks in at most 2 jobs unless told a count:
/// with neither `LSC_CHECK_JOBS`, `LSC_JOBS` nor a host reservation, its
/// `check jobs:` line names the smaller of 2 and the workers `lsc check`
/// takes on the same machine (no line where that is 1); `LSC_CHECK_JOBS=6`
/// gives 6 workers, and `LSC_JOBS=7`, a reservation's `LSC_RESERVED_JOBS=7`
/// or the older `PICK_JOBS=7` (which an exclusive whole-host claim leaves
/// while it unsets `LSC_JOBS`) the workers each gives `lsc check`, past the cap;
/// an invalid reservation (`PICK_JOBS=0`) is as none.
#[test]
fn a_build_with_no_store_checks_in_at_most_two_jobs_unless_told() {
    let directory = scratch("no-home-cap");
    let program = check_jobs_programs().into_iter().next().unwrap();
    let exe = directory.join("exe");
    let workers = |command: &str, set: &[(&str, &str)]| -> usize {
        let args = if command == "build" {
            vec!["build", program.as_str(), "-o", exe.to_str().unwrap()]
        } else {
            vec!["check", program.as_str()]
        };
        let cache = directory.join(format!("cache-{command}-{}", set.len()));
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&cache).unwrap();
        let mut run = kept_command(&args, &cache, "4", "on", true);
        run.env_remove("HOME").env_remove("XDG_CACHE_HOME").env_remove("LSC_CHECK_JOBS");
        for (name, value) in set {
            run.env(name, value);
        }
        let out = cpu_limit::run_group(&mut run, CHECK_LIMIT)
            .unwrap_or_else(|error| panic!("lsc {args:?} {set:?} {error}"));
        assert!(out.status.success(), "lsc {args:?} {set:?} failed:\n{}", printed(&out));
        let line = jobs_line(&out);
        if line.is_empty() {
            return 1;
        }
        let count = line.split(" by ").nth(1).and_then(|rest| rest.split(' ').next());
        count.and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("lsc {args:?} {set:?}: {line}"))
    };
    let mut failures = Vec::new();
    let checked = workers("check", &[]);
    let built = workers("build", &[]);
    if built != checked.min(2) {
        failures.push(format!("a build with no store checked by {built} workers, not min(2, {checked})"));
    }
    let told = workers("build", &[("LSC_CHECK_JOBS", "6")]);
    if told != 6 {
        failures.push(format!("a build with no store and LSC_CHECK_JOBS=6 checked by {told} workers"));
    }
    for name in ["LSC_JOBS", "LSC_RESERVED_JOBS", "PICK_JOBS"] {
        let given = workers("build", &[(name, "7")]);
        let given_check = workers("check", &[(name, "7")]);
        if given != given_check {
            failures.push(format!(
                "a build with no store and {name}=7 checked by {given} workers, lsc check by {given_check}"
            ));
        }
    }
    let invalid = workers("build", &[("PICK_JOBS", "0")]);
    if invalid != checked.min(2) {
        failures.push(format!(
            "a build with no store and PICK_JOBS=0 checked by {invalid} workers, not min(2, {checked})"
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Bare `lsc ... -o` (the raw build form that `lsc test`, `lsc run` and
/// direct `lsc ... -o` invocations use, covering both the single-path
/// `build` and multi-path `buildSources` entry points) keeps its check
/// serial (`noCheckCache`) and lowers each module's runs via
/// `runsWithoutStore`, just like storeless `lsc build`. Explicit
/// `--lower-jobs <n>` and `LSC_LOWER_CACHE=off` stay on `lowerJobs`, and
/// every variant produces byte-for-byte identical ELFs, matching
/// `lsc build`.
#[test]
fn raw_build_lowers_in_jobs_like_storeless_lsc_build() {
    let directory = scratch("raw-storeless");
    let mut failures = Vec::new();
    let unstored = |out: &Output| text(&out.stderr).contains("lsc build: lowering without a store: ");

    // Build a multi-module test directory (covering `--tests --reached-only
    // --checked-bounds` and both single-path directory and multi-path file
    // invocations of the raw build form).
    let proj = directory.join("proj");
    std::fs::create_dir_all(proj.join("mod_a")).unwrap();
    std::fs::create_dir_all(proj.join("mod_b")).unwrap();
    std::fs::create_dir_all(proj.join("mod_c")).unwrap();
    std::fs::create_dir_all(proj.join("mod_d")).unwrap();
    std::fs::write(
        proj.join("mod_a/a.lsc"),
        "pub fn double(n: int in 0..1000) -> int:\n  n + n\n\npub fn label(n: int in 0..1000) -> str:\n  f'a:${double(n)}'\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("mod_b/b.lsc"),
        "import mod_a\n\npub fn combine(n: int in 0..500) -> str:\n  mod_a.label(n) + \":\" + mod_a.label(n + 1)\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("mod_c/c.lsc"),
        "import mod_b\n\npub fn tag(n: int in 0..500) -> str:\n  \"c:\" + mod_b.combine(n)\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("mod_d/d.lsc"),
        "import mod_c\n\npub fn finish(n: int in 0..500) -> str:\n  \"d:\" + mod_c.tag(n)\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("helper.lsc"),
        "import mod_d\n\nfn summary(n: int in 0..500) -> str:\n  mod_d.finish(n)\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("basic.test.lsc"),
        "error struct CheckErr:\n  message: str\n\nfn checkSummary() -> null | CheckErr:\n  got = summary(7)\n  if got != \"d:c:a:14:a:16\": return CheckErr(message: got)\n  null\n\ndescribe \"raw storeless\":\n  it \"combines modules\":\n    checkSummary()!\n",
    )
    .unwrap();

    // Case 1: single-path raw build (`compiler/lsc/build.lsc`) on a test
    // directory with `--tests --reached-only --checked-bounds`, plus parity
    // against `lsc build --target x86_64-linux --tests --reached-only --checked-bounds`.
    // Case 2: multi-path raw build (`compiler/lsc/driver.lsc`, `buildSources`)
    // passing both root files explicitly.
    let proj_str = proj.to_string_lossy().into_owned();
    let helper_str = proj.join("helper.lsc").to_string_lossy().into_owned();
    let test_str = proj.join("basic.test.lsc").to_string_lossy().into_owned();

    let ways = [
        // (name, extra_args, lower_env, keep_static_env, expect_unstored)
        ("serial", &["--lower-jobs", "1"][..], None, None, false),
        ("default", &[][..], None, None, true),
        ("lower-verify", &[][..], Some("verify"), None, true),
        ("lower-off", &[][..], Some("off"), None, false),
        ("lower-off-unstatic", &[][..], Some("off"), Some("off"), false),
        ("lower-jobs-2", &["--lower-jobs", "2"][..], None, None, false),
    ];

    for (case_name, source_args, extra_flags, compare_lsc_build) in [
        ("dir-tests", vec![proj_str.as_str()], vec!["--tests", "--reached-only", "--checked-bounds"], true),
        (
            "multi-path",
            vec![helper_str.as_str(), test_str.as_str()],
            vec!["--reached-only", "--checked-bounds"],
            false,
        ),
    ] {
        let mut serial_bytes: Option<Vec<u8>> = None;
        for &(way, way_flags, lower_env, keep_static_env, expect_unstored) in &ways {
            let exe_dir = directory.join(format!("exe-{case_name}-{way}"));
            std::fs::create_dir_all(&exe_dir).unwrap();
            let exe = exe_dir.join("out");
            let exe_str = exe.to_string_lossy().into_owned();
            let mut args: Vec<&str> = Vec::new();
            args.extend_from_slice(&extra_flags);
            args.extend_from_slice(way_flags);
            args.extend_from_slice(&["--target", "x86_64-linux"]);
            args.extend_from_slice(&source_args);
            args.extend_from_slice(&["-o", exe_str.as_str()]);

            let cache = directory.join(format!("cache-{case_name}-{way}"));
            let _ = std::fs::remove_dir_all(&cache);
            std::fs::create_dir_all(&cache).unwrap();
            let mut cmd = kept_command(&args, &cache, "4", "verify", true);
            cmd.env_remove("HOME").env_remove("XDG_CACHE_HOME");
            if let Some(val) = lower_env {
                cmd.env("LSC_LOWER_CACHE", val);
            }
            if let Some(val) = keep_static_env {
                cmd.env("LSC_KEEP_FACTS_STATIC", val);
            }
            let out = cpu_limit::run_group(&mut cmd, CHECK_LIMIT)
                .unwrap_or_else(|error| panic!("lsc {args:?} ({case_name}/{way}) {error}"));
            if !out.status.success() {
                failures.push(format!("{case_name}/{way} failed:\n{}", printed(&out)));
                continue;
            }
            let bytes = std::fs::read(&exe).ok();
            if bytes.is_none() {
                failures.push(format!("{case_name}/{way} wrote no executable"));
                continue;
            }
            if way == "serial" {
                serial_bytes = bytes;
            } else if bytes != serial_bytes {
                failures.push(format!(
                    "{case_name}/{way} produced different ELF bytes than serial (`--lower-jobs 1`)"
                ));
            }
            let line = jobs_line(&out);
            if !line.is_empty() {
                failures.push(format!("{case_name}/{way}: raw build checked in jobs: {line}"));
            }
            if unstored(&out) != expect_unstored {
                failures.push(format!(
                    "{case_name}/{way}: unstored={}, expected {expect_unstored}:\n{}",
                    unstored(&out),
                    text(&out.stderr)
                ));
            }
        }
        if compare_lsc_build {
            let exe_dir = directory.join(format!("exe-{case_name}-lsc-build"));
            std::fs::create_dir_all(&exe_dir).unwrap();
            let exe = exe_dir.join("out");
            let exe_str = exe.to_string_lossy().into_owned();
            let mut args: Vec<&str> = vec!["build", "--target", "x86_64-linux"];
            args.extend_from_slice(&extra_flags);
            args.extend_from_slice(&source_args);
            args.extend_from_slice(&["-o", exe_str.as_str()]);
            let cache = directory.join(format!("cache-{case_name}-lsc-build"));
            let _ = std::fs::remove_dir_all(&cache);
            std::fs::create_dir_all(&cache).unwrap();
            let mut cmd = kept_command(&args, &cache, "4", "on", true);
            cmd.env_remove("HOME").env_remove("XDG_CACHE_HOME");
            let out = cpu_limit::run_group(&mut cmd, CHECK_LIMIT)
                .unwrap_or_else(|error| panic!("lsc {args:?} {error}"));
            if !out.status.success() {
                failures.push(format!("{case_name}/lsc-build failed:\n{}", printed(&out)));
            } else {
                let bytes = std::fs::read(&exe).ok();
                if bytes != serial_bytes {
                    failures.push(format!("{case_name}: bare `lsc` ELF bytes differ from `lsc build`"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The names at the top of `dir`, sorted.
fn top_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `lsc_kept` with `LSC_CHECK_RUN_MAX` set: the most functions a
/// storeless job's run holds.
/// With `log`, the caches log (`LSC_BUILD_CACHE_LOG=1`), whose `check jobs:
/// N runs` line shows the cut.
fn lsc_cut(args: &[&str], cache: &Path, jobs: &str, run_max: &str, log: bool) -> Output {
    let _ = std::fs::remove_dir_all(cache);
    std::fs::create_dir_all(cache).unwrap();
    let mut command = kept_command(args, cache, jobs, "off", log);
    command.env("LSC_CHECK_RUN_MAX", run_max);
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc {args:?} ({jobs} jobs, runs of {run_max}) {error}"))
}

/// With no store, a run cut into pieces, down to
/// one function each, checks as the serial loop does, in `lsc check` and
/// `lsc fix --check` alike: the same stdout, stderr and exit code, and
/// nothing written into the cache home. tests/check_jobs/cut-tail's run of
/// seven functions has its error in the last, so a piece that loses the
/// run's tail differs from the serial loop (an earlier cut reported no error there); its log shows the run cut.
#[test]
fn cut_runs_match_the_serial_loop() {
    let directory = scratch("cut-runs");
    let mut failures = Vec::new();
    for program in check_jobs_programs() {
        for args in [vec!["check", program.as_str()], vec!["fix", "--check", program.as_str()]] {
            let serial = lsc_kept(&args, &directory.join("serial"), "1", "off", false);
            for run_max in ["1", "2", "3", "64"] {
                let cache = directory.join(format!("cut-{run_max}"));
                let out = lsc_cut(&args, &cache, "4", run_max, false);
                if out.status.code() != serial.status.code()
                    || out.stdout != serial.stdout
                    || out.stderr != serial.stderr
                {
                    failures.push(format!(
                        "lsc {args:?} at 4 jobs, runs of at most {run_max}, differs from the serial loop:\n{}\nserial:\n{}",
                        printed(&out),
                        printed(&serial)
                    ));
                }
                if std::fs::read_dir(&cache).map(|mut d| d.next().is_some()).unwrap_or(false) {
                    failures.push(format!(
                        "lsc {args:?} with runs of {run_max} and no store wrote into its cache home"
                    ));
                }
            }
        }
    }
    // cut-tail: the serial loop reports the type error in `a`'s last
    // function, and with runs of 2 and 3 the job loop stops at a later run
    // than with 64, which keeps `a` whole: its log's `check jobs: stopped
    // at run N`.
    let tail = "tests/check_jobs/cut-tail/main.lsc";
    let serial = lsc_kept(&["check", tail], &directory.join("serial"), "1", "off", false);
    let said = printed(&serial);
    if !said.contains("cut-tail/a/a.lsc:") || !said.contains("expected `int`, found `str`") {
        failures.push(format!("the serial check of {tail} does not report `a.seven`'s error:\n{said}"));
    }
    let runs_at = |run_max: &str| -> Option<u64> {
        let out = lsc_cut(&["check", tail], &directory.join("log"), "4", run_max, true);
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        text.lines().find_map(|line| {
            let at = line.find("check jobs: stopped at run ")?;
            line[at + "check jobs: stopped at run ".len()..].split(' ').next()?.parse().ok()
        })
    };
    let whole = runs_at("64");
    // The failing run's stop drains the queued runs, and its line carries
    // the drain's count; the count
    // can be 0, where the workers have already taken every run.
    let stopped = lsc_cut(&["check", tail], &directory.join("log"), "4", "2", true);
    let said = text(&stopped.stderr);
    if !said
        .lines()
        .any(|line| line.contains("check jobs: stopped at run ") && line.contains(" queued runs not started"))
    {
        failures.push(format!(
            "{tail}: the `check jobs: stopped at run` line does not count the queued runs it drained:\n{said}"
        ));
    }
    for run_max in ["2", "3"] {
        let cut = runs_at(run_max);
        if cut.is_none() || whole.is_none() || cut <= whole {
            failures.push(format!(
                "{tail}: with runs of at most {run_max} the loop stops at run {cut:?}, with runs of 64 at run {whole:?}: the run was not cut"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// lsc run in the repository with `args`, `LSC_CHECK_JOBS=jobs` and
/// `LSC_CHECK_CACHE=mode`, with an empty cache home at `cache` (made
/// first, so that a write into it shows), no stdin and the other cache
/// switches cleared; with `log`, the caches log (`LSC_BUILD_CACHE_LOG=1`).
fn lsc_kept(args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Output {
    lsc_kept_in(&root(), args, cache, jobs, mode, log)
}

/// `lsc_kept` run with working directory `dir`.
fn lsc_kept_in(dir: &Path, args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Output {
    let _ = std::fs::remove_dir_all(cache);
    std::fs::create_dir_all(cache).unwrap();
    let mut command = kept_command_in(dir, args, cache, jobs, mode, log);
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc {args:?} ({jobs} jobs, cache {mode}) {error}"))
}

/// `lsc_kept`'s and `lsc_cut`'s command: lsc in the repository with
/// `args`, from the empty environment every lsc run here starts from
/// (`check_env`), but with `HOME` and `TMPDIR` at a folder beside the
/// cache home `cache`, not in it, since their tests read whether anything
/// was written into the cache home.
fn kept_command(args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Command {
    kept_command_in(&root(), args, cache, jobs, mode, log)
}

/// `kept_command` with working directory `dir`.
fn kept_command_in(dir: &Path, args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Command {
    let tmp = PathBuf::from(format!("{}-tmp", cache.display()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut command = Command::new(lsc());
    command.current_dir(dir).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(dir, cache, jobs, log, mode) {
        let value =
            if name == "TMPDIR" || name == "HOME" { tmp.to_string_lossy().into_owned() } else { value };
        command.env(name, value);
    }
    command
}

/// A program of a root and module `m`, whose eight functions are one
/// check run: `f5` returns `five`, which is "five" for a clean program;
/// with `early_task`, `f2` starts a task on `f1`, so every piece after
/// the first must guess that a task has started.
fn pieces_program(dir: &Path, five: &str, early_task: bool) {
    std::fs::create_dir_all(dir.join("m")).unwrap();
    // `f2` waits on its task where it starts one, so the root waits for it.
    let main = if early_task {
        "import m\n\nfn main[log, task]():\n  two <= m.f2()\n  log(m.f1() + two + m.f3() + m.f4() + m.f5() + m.f6() + m.f7() + m.f8())\n"
    } else {
        "import m\n\nfn main[log]():\n  log(m.f1() + m.f2() + m.f3() + m.f4() + m.f5() + m.f6() + m.f7() + m.f8())\n"
    };
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    let mut module = String::new();
    for (i, word) in ["one", "two", "three", "four", "five", "six", "seven", "eight"].iter().enumerate() {
        if i == 1 && early_task {
            module.push_str("pub fn f2[task]() -> str:\n  h = task f1()\n  v <= h\n  v + \"two\"\n\n");
            continue;
        }
        let body = if i == 4 { five.to_string() } else { format!("\"{word}\"") };
        module.push_str(&format!("pub fn f{}() -> str:\n  {body}\n\n", i + 1));
    }
    std::fs::write(dir.join("m/m.lsc"), module).unwrap();
}

/// lsc with `args` in `dir`, with the check cache in `mode` and its store
/// at `cache` (kept between calls), `LSC_CHECK_JOBS=jobs` and runs of at
/// most two functions (`LSC_CHECK_RUN_MAX`); with `log`, the caches log.
fn lsc_pieces(dir: &Path, args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Output {
    std::fs::create_dir_all(cache).unwrap();
    std::fs::create_dir_all(cache.join("tmp")).unwrap();
    let mut command = Command::new(lsc());
    command.current_dir(dir).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(dir, cache, jobs, log, mode) {
        command.env(name, value);
    }
    command.env("LSC_CHECK_RUN_MAX", "2");
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc {args:?} in {} ({jobs} jobs) {error}", dir.display()))
}

/// With a store, a long run that the
/// cache misses alone, as an edit of one module's bodies makes, is checked
/// in pieces, each a job, by at most `LSC_CHECK_JOBS` workers, merged in
/// order. After a warm check (or build), an edit of `m.f5` that stays
/// clean and one that makes it fail each give at 4 jobs what they give at
/// 1: the same stdout, stderr and exit code, and for a build the same
/// executable. The caches log shows the clean edit's four pieces all
/// merged, also where `f2` starts a task (each piece's own guess) and under
/// `verify`, and the failing edit's third piece checked again.
#[test]
fn a_missed_run_with_a_store_checks_in_pieces_as_the_serial_loop() {
    let directory = scratch("pieces-store");
    let mut failures = Vec::new();
    let cases: [(&str, &str, bool, &str, &str); 5] = [
        ("check-clean", "\"FIVE\"", false, "check", "in 4 pieces by 4 workers, 4 merged"),
        ("check-failing", "5", false, "check", "from piece 3 checked again"),
        ("check-task", "\"FIVE\"", true, "check", "in 4 pieces by 4 workers, 4 merged"),
        ("build-clean", "\"FIVE\"", false, "build", "in 4 pieces by 4 workers, 4 merged"),
        ("build-failing", "5", false, "build", "from piece 3 checked again"),
    ];
    for (name, five, early_task, command, logged) in cases {
        // Each run's output with its own folder written `<dir>`, as a build
        // names the executable it wrote.
        let run = |jobs: &str, mode: &str, log: bool| -> (Output, Option<Vec<u8>>, String, String) {
            let tag = format!("{name}-{jobs}-{mode}-{log}");
            let dir = directory.join(format!("prog-{tag}"));
            let cache = directory.join(format!("cache-{tag}"));
            let out = dir.join("out");
            let out_arg = out.to_string_lossy().into_owned();
            let args: Vec<&str> = if command == "build" {
                vec!["build", "main.lsc", "-o", &out_arg]
            } else {
                vec!["check", "main.lsc"]
            };
            pieces_program(&dir, "\"five\"", early_task);
            let warm = lsc_pieces(&dir, &args, &cache, jobs, mode, false);
            assert!(warm.status.success(), "the warm {command} of {tag} failed:\n{}", printed(&warm));
            let _ = std::fs::remove_file(&out);
            pieces_program(&dir, five, early_task);
            let output = lsc_pieces(&dir, &args, &cache, jobs, mode, log);
            let shown = dir.to_string_lossy().into_owned();
            let stdout = text(&output.stdout).replace(&shown, "<dir>");
            let stderr = text(&output.stderr).replace(&shown, "<dir>");
            (output, std::fs::read(&out).ok(), stdout, stderr)
        };
        let (serial, serial_exe, serial_out, serial_err) = run("1", "on", false);
        let (jobs, jobs_exe, jobs_out, jobs_err) = run("4", "on", false);
        if jobs.status.code() != serial.status.code() || jobs_out != serial_out || jobs_err != serial_err {
            failures.push(format!(
                "{name} at 4 jobs differs from the serial loop:\n{}\nserial:\n{}",
                printed(&jobs),
                printed(&serial)
            ));
        }
        if jobs_exe != serial_exe {
            failures.push(format!("{name}: the executable at 4 jobs differs from the serial loop's"));
        }
        let (log_run, _, _, _) = run("4", "on", true);
        if !text(&log_run.stderr).contains(logged) {
            failures.push(format!("{name} at 4 jobs: the log has no `{logged}`:\n{}", printed(&log_run)));
        }
        if name == "check-clean" {
            let (verified, _, _, _) = run("4", "verify", true);
            if !verified.status.success() || !text(&verified.stderr).contains(logged) {
                failures.push(format!("{name} under verify at 4 jobs:\n{}", printed(&verified)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A folder program whose root module keeps its three files in a row (no
/// slots, so no file group can cut it: check_cache.lsc,
/// `checkFileGroupsRows`), with seven functions (`main`, `a1` to `a3`, `b1`
/// to `b3`), and a module `m` of one file. `three` is `a3`'s body and
/// `one` `m.g1`'s.
fn in_row_program(dir: &Path, three: &str, one: &str) {
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "import m\n\nfn main[log]():\n  log(a1() + a2() + a3() + b1() + b2() + b3() + m.g1() + m.g2())\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("a.lsc"),
        format!("fn a1() -> str:\n  \"one\"\n\nfn a2() -> str:\n  \"two\"\n\nfn a3() -> str:\n  {three}\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("b.lsc"),
        "fn b1() -> str:\n  \"b1\"\n\nfn b2() -> str:\n  \"b2\"\n\nfn b3() -> str:\n  \"b3\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("m/m.lsc"),
        format!("pub fn g1() -> str:\n  {one}\n\npub fn g2() -> str:\n  \"g2\"\n"),
    )
    .unwrap();
}

/// `lsc_pieces` with each module's floor of functions at 1
/// (`LSC_TEST_CHECK_GROUP_FLOOR`), so the root module of `in_row_program`
/// is large enough to cut, and `set` added to the environment.
fn lsc_in_row(dir: &Path, args: &[&str], cache: &Path, way: &str, set: &[(&str, &str)], log: bool) -> Output {
    std::fs::create_dir_all(cache).unwrap();
    std::fs::create_dir_all(cache.join("tmp")).unwrap();
    let mut command = Command::new(lsc());
    command.current_dir(dir).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(dir, cache, way, log, "on") {
        command.env(name, value);
    }
    command.env("LSC_CHECK_RUN_MAX", "2").env("LSC_TEST_CHECK_GROUP_FLOOR", "1");
    for (name, value) in set {
        command.env(name, value);
    }
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc {args:?} in {} ({way}) {error}", dir.display()))
}

/// `in_row_program`'s bodies before any edit.
const THREE_G1: (&str, &str) = ("\"three\"", "\"g1\"");

/// A cold cached build starts its job loop at the first run, and the root
/// module of a folder program, whose files are in a row, is one long run:
/// queued whole, that one job bounded the loop (compiler/lsc's 390 files,
/// 13.5 s of 15.2 s on 15 workers, Dec 24 2026). Now the loop leaves such a run
/// out of its queue and checks it at its turn in pieces of
/// `LSC_CHECK_RUN_MAX` functions on the same workers
/// (`check_cache.lsc`, `checkJobPieced`). At 4 jobs, cold, the build gives
/// the executable the serial loop and a build without the cache give, and
/// its log says the run was left out and its pieces all merged, none
/// checked again; so it does under `verify`, and with
/// `LSC_CHECK_JOB_PIECES=off`, the kill switch, which leaves nothing out.
/// The run stays one cache entry, kept after its last piece merged: in the
/// same cache, a body edit of `m.g1` alone reads the root's run back (a
/// plain hit, no pieces, nothing left out of the queue) and checks only
/// `m` again; then a body edit of `a3` reads `m`'s run back and checks the
/// root again. Each gives the executable a build of the same program
/// without the cache gives.
#[test]
fn a_cold_cached_build_pieces_a_root_module_in_a_row_on_its_workers() {
    let directory = scratch("in-row-pieces");
    let mut failures = Vec::new();
    let left_out = "long runs of modules in a row not queued";
    let build =
        |tag: &str, (three, one): (&str, &str), way: &str, set: &[(&str, &str)], log: bool, fresh: bool| {
            let dir = directory.join(format!("prog-{tag}"));
            let cache = directory.join(format!("cache-{tag}"));
            if fresh {
                let _ = std::fs::remove_dir_all(&dir);
                let _ = std::fs::remove_dir_all(&cache);
            }
            in_row_program(&dir, three, one);
            let out = dir.join("out");
            let _ = std::fs::remove_file(&out);
            let out_arg = out.to_string_lossy().into_owned();
            let output = lsc_in_row(&dir, &["build", ".", "-o", &out_arg], &cache, way, set, log);
            let exe = std::fs::read(&out).ok();
            (output, exe)
        };
    let (reference, reference_exe) = build("off", THREE_G1, "off", &[], false, true);
    assert!(reference.status.success(), "the build without the cache failed:\n{}", printed(&reference));
    assert!(reference_exe.is_some(), "the build without the cache wrote no executable");
    let (serial, serial_exe) = build("serial", THREE_G1, "1", &[], true, true);
    if !serial.status.success() || serial_exe != reference_exe {
        failures.push(format!(
            "the serial cold build differs from the build without the cache:\n{}",
            printed(&serial)
        ));
    }
    for (tag, set) in [
        ("jobs", vec![]),
        ("verify", vec![("LSC_CHECK_CACHE", "verify")]),
        ("off", vec![("LSC_CHECK_JOB_PIECES", "off")]),
    ] {
        let (cold, cold_exe) = build(&format!("cold-{tag}"), THREE_G1, "4", &set, true, true);
        let err = text(&cold.stderr);
        if !cold.status.success() || cold_exe != reference_exe {
            failures.push(format!(
                "{tag}: the cold build at 4 jobs differs from the build without the cache:\n{}",
                printed(&cold)
            ));
            continue;
        }
        let jobs = jobs_line(&cold);
        if !jobs.contains(" 0 checked again") {
            failures.push(format!("{tag}: the jobs line checked a run again: {jobs}\n{err}"));
        }
        let pieces = err.lines().find(|line| line.contains(": check pieces of ")).unwrap_or("");
        if tag == "off" {
            if err.contains(left_out) || !pieces.is_empty() {
                failures.push(format!(
                    "{tag}: LSC_CHECK_JOB_PIECES=off still left the root to its pieces:\n{err}"
                ));
            }
            continue;
        }
        if !err.contains(&format!("check in row: 1 {left_out}")) {
            failures.push(format!(
                "{tag}: the log does not say the root's run was left out of the queue:\n{err}"
            ));
        }
        // `... <n> functions in <p> pieces by <w> workers, <m> merged in ...`
        let count = |after: &str, before: &str| -> Option<usize> {
            pieces
                .split(after)
                .nth(1)
                .and_then(|rest| rest.split(before).next())
                .and_then(|n| n.trim().parse().ok())
        };
        let cut = count(" functions in ", " pieces");
        let merged = pieces
            .split(" workers, ")
            .nth(1)
            .and_then(|rest| rest.split(" merged").next())
            .and_then(|n| n.parse::<usize>().ok());
        if cut.is_none() || cut < Some(2) || merged != cut || pieces.contains("checked again") {
            failures.push(format!("{tag}: the root's pieces did not all merge: `{pieces}`\n{err}"));
        }
    }
    // The warm build of an edit of `m.g1`'s body alone, in the cache of the
    // cold build at 4 jobs: the root's run, kept after its pieces, is read
    // back.
    let (m_ref, m_ref_exe) = build("off-m", ("\"three\"", "\"G1\""), "off", &[], false, true);
    assert!(m_ref.status.success(), "the m-edited build without the cache failed:\n{}", printed(&m_ref));
    let (m_warm, m_warm_exe) = build("cold-jobs", ("\"three\"", "\"G1\""), "4", &[], true, false);
    let m_err = text(&m_warm.stderr);
    let hit_names: Vec<&str> =
        m_err.lines().filter_map(|line| line.strip_prefix("lsc build: check hit ")).collect();
    let miss_names: Vec<&str> =
        m_err.lines().filter_map(|line| line.strip_prefix("lsc build: check miss ")).collect();
    // The root's plain hit: any run but `m` and the functions past the
    // modules, read back as an entry (not a kept job).
    let root_hit =
        hit_names.iter().any(|name| *name != "m" && !name.starts_with("the ") && !name.contains(": "));
    if !m_warm.status.success() || m_warm_exe != m_ref_exe {
        failures.push(format!(
            "the warm build after the edit of m differs from its build without the cache:\n{}",
            printed(&m_warm)
        ));
    } else if !root_hit
        || miss_names.iter().any(|name| *name != "m")
        || m_err.contains(": check pieces of ")
        || m_err.contains("check in row:")
    {
        failures.push(format!(
            "the warm build after the edit of m did not read the root's run back whole (hits {hit_names:?}, misses {miss_names:?}):\n{m_err}"
        ));
    }
    // The warm build of an edit of `a3`'s body too, in the same cache.
    let (edited_ref, edited_ref_exe) = build("off-edited", ("\"THREE\"", "\"G1\""), "off", &[], false, true);
    assert!(
        edited_ref.status.success(),
        "the edited build without the cache failed:\n{}",
        printed(&edited_ref)
    );
    let (warm, warm_exe) = build("cold-jobs", ("\"THREE\"", "\"G1\""), "4", &[], true, false);
    let warm_err = text(&warm.stderr);
    if !warm.status.success() || warm_exe != edited_ref_exe {
        failures.push(format!(
            "the warm build after the edit differs from the edited build without the cache:\n{}",
            printed(&warm)
        ));
    } else if !warm_err.contains("lsc build: check hit ") {
        failures.push(format!("the warm build after the edit read no run back:\n{warm_err}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A check that fails after the loop writes no
/// `check jobs:` summary, so the loop's counts are logged as `check failed
/// after the loop: ...`, on both of its failure returns: the last function
/// (checked alone after the loop) failing, here `n.d` returning an int for
/// a String; and the passes after the loop (`checkEnd`) failing while every
/// function checks clean, here a task that is never waited (`checkUses`).
/// Each, at 4 jobs with the store on, fails as at 1 and logs that line.
#[test]
fn a_check_that_fails_after_the_loop_logs_the_loops_counts() {
    let directory = scratch("fails-after-loop");
    let mut failures = Vec::new();
    let cases = [
        (
            "last-function",
            "pub fn c() -> str:\n  \"c\"\n\npub fn d() -> str:\n  4\n",
            "import m\nimport n\n\nfn main[log]():\n  log(m.a() + m.b() + n.c() + n.d() + tail())\n\nfn tail() -> str:\n  \"t\"\n",
        ),
        (
            "check-end",
            "pub fn c() -> str:\n  \"c\"\n\npub fn d() -> str:\n  \"d\"\n",
            "import m\nimport n\n\nfn work() -> int:\n  1\n\nfn main[log, task]():\n  h = task work()\n  log(m.a() + m.b() + n.c() + n.d())\n",
        ),
    ];
    for (name, n_source, main_source) in cases {
        let program = directory.join(format!("prog-{name}"));
        std::fs::create_dir_all(program.join("m")).unwrap();
        std::fs::create_dir_all(program.join("n")).unwrap();
        std::fs::write(
            program.join("m/m.lsc"),
            "pub fn a() -> str:\n  \"a\"\n\npub fn b() -> str:\n  \"b\"\n",
        )
        .unwrap();
        std::fs::write(program.join("n/n.lsc"), n_source).unwrap();
        std::fs::write(program.join("main.lsc"), main_source).unwrap();
        let run = |jobs: &str, log: bool| -> Output {
            let cache = directory.join(format!("cache-{name}-{jobs}-{log}"));
            let _ = std::fs::remove_dir_all(&cache);
            std::fs::create_dir_all(cache.join("tmp")).unwrap();
            let mut command = Command::new(lsc());
            command.current_dir(&program).stdin(Stdio::null()).env_clear().args(["check", "main.lsc"]);
            for (key, value) in check_env(&program, &cache, jobs, log, "on") {
                command.env(key, value);
            }
            cpu_limit::run_group(&mut command, Duration::from_secs(600))
                .unwrap_or_else(|error| panic!("lsc check {name} ({jobs} jobs) {error}"))
        };
        let serial = run("1", false);
        let jobs = run("4", false);
        if serial.status.success()
            || jobs.status.code() != serial.status.code()
            || jobs.stdout != serial.stdout
            || jobs.stderr != serial.stderr
        {
            failures.push(format!("{name}: at 4 jobs the failing check differs from the serial loop's, or passed:\n{}\nserial:\n{}", printed(&jobs), printed(&serial)));
        }
        let logged = run("4", true);
        let said = text(&logged.stderr);
        if !said
            .lines()
            .any(|line| line.contains(": check failed after the loop: ") && line.contains(" merged, "))
        {
            failures.push(format!(
                "{name}: no `check failed after the loop:` line with the loop's counts:\n{said}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A root and modules `m` and `n`, with `tag` in the root's and `m.a`'s
/// strings: a check after another `tag` misses the root and `m` and hits
/// `n`, so the job loop starts (at the second miss in a row) before `n`.
fn verify_hook_program(dir: &Path, tag: &str) {
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::create_dir_all(dir.join("n")).unwrap();
    std::fs::write(
        dir.join("m/m.lsc"),
        format!("pub fn a() -> str:\n  \"a{tag}\"\n\npub fn b() -> str:\n  \"b\"\n"),
    )
    .unwrap();
    std::fs::write(dir.join("n/n.lsc"), "pub fn c() -> str:\n  \"c\"\n\npub fn d() -> str:\n  \"d\"\n")
        .unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        format!("import m\nimport n\n\nfn main[log]():\n  log(m.a() + m.b() + n.c() + n.d() + \"{tag}\")\n"),
    )
    .unwrap();
}

/// The `verify` failures inside the job loop log
/// the loop's counts as `check failed in the loop: ...`. `LSC_TEST_CHECK_VERIFY`
/// (check_cache.lsc, `checkTestVerify`) forces the difference at `n`'s kept
/// check, which hits after the job loop has started: `delta:n` makes it
/// differ from checking it again, `fresh:n` makes checking it again fail.
/// Each fails with its verify error and logs the line; with no hook the same
/// verify check passes.
#[test]
fn verify_failures_in_the_loop_log_the_loops_counts() {
    let directory = scratch("verify-in-loop");
    let mut failures = Vec::new();
    for (hook, said) in [
        ("", ""),
        ("delta:n", "LSC_CHECK_CACHE=verify: the kept check of n differs from checking it again"),
        (
            "fresh:n",
            "LSC_CHECK_CACHE=verify: the kept check of n passed where checking every function failed",
        ),
    ] {
        let tag = if hook.is_empty() { "none".to_string() } else { hook.replace(':', "-") };
        let program = directory.join(format!("prog-{tag}"));
        let cache = directory.join(format!("cache-{tag}"));
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(cache.join("tmp")).unwrap();
        let run = |mode: &str, log: bool, hook: &str| -> Output {
            let mut command = Command::new(lsc());
            command.current_dir(&program).stdin(Stdio::null()).env_clear().args(["check", "main.lsc"]);
            for (key, value) in check_env(&program, &cache, "4", log, mode) {
                command.env(key, value);
            }
            if !hook.is_empty() {
                command.env("LSC_TEST_CHECK_VERIFY", hook);
            }
            cpu_limit::run_group(&mut command, Duration::from_secs(600))
                .unwrap_or_else(|error| panic!("lsc check ({tag}) {error}"))
        };
        verify_hook_program(&program, "one");
        let warm = run("on", false, "");
        if !warm.status.success() {
            failures.push(format!("{tag}: the warm check failed:\n{}", printed(&warm)));
            continue;
        }
        verify_hook_program(&program, "two");
        let out = run("verify", true, hook);
        let err = text(&out.stderr);
        if hook.is_empty() {
            if !out.status.success() {
                failures.push(format!("with no hook the verify check failed:\n{}", printed(&out)));
            }
            continue;
        }
        if out.status.success() || !err.contains(said) {
            failures.push(format!("{hook}: no `{said}`:\n{}", printed(&out)));
        }
        if !err.lines().any(|line| {
            line.contains(": check failed in the loop: ")
                && line.contains(" runs from run 1 ")
                && line.contains(" merged, ")
        }) {
            failures
                .push(format!("{hook}: no `check failed in the loop:` line with the loop's counts:\n{err}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// In a `--tests` build that has functions ordered after `testMain`'s
/// synthesized `main` (e.g. struct-spread helpers or json codecs, as in
/// `compiler/lsc --tests`), `main` lands inside the check-job loop instead of
/// `ordered.last`. Because `main` calls every `test$k` and reads
/// `typer.test_returns` written by earlier test runs, queuing `main` to a
/// worker job is refused at merge whenever any test infers an error return
/// (`a read of an entry an earlier run wrote`), causing a full serial recheck.
/// Skipping queuing `testMain`'s `main` (and isolating it in `checkRunsCut`)
/// avoids the doomed worker job, merges all other runs with `0 checked again`,
/// and produces byte-identical ELFs across serial, 2-job, 4-job storeless,
/// and cached `verify` builds.
#[test]
fn storeless_test_build_skips_queuing_test_main() {
    let directory = scratch("storeless-test-main");
    let proj = directory.join("pkg");
    std::fs::create_dir_all(proj.join("helper")).unwrap();
    std::fs::write(
        proj.join("helper/helper.lsc"),
        r#"pub struct Boxed:
  a: int
  b: int

pub fn bump(x: Boxed) -> Boxed:
  Boxed(...x, a: x.a.add(1, saturate))

pub fn plusOne(n: int) -> int:
  n.add(1, saturate)
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("pkg.lsc"),
        r#"import helper

pub error struct Fail:
  message: str

pub fn checkEq(got: int, want: int) -> null | Fail:
  if got != want: return Fail(message: "mismatch")
  null

pub fn bumped(a: int, b: int) -> int:
  helper.plusOne(helper.bump(helper.Boxed(a: a, b: b)).a)
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("pkg.test.lsc"),
        r#"describe "pkg":
  it "bumps":
    checkEq(bumped(1, 2), 3)!
  it "checks":
    checkEq(bumped(3, 4), 5)!
"#,
    )
    .unwrap();
    let proj_str = proj.to_string_lossy().into_owned();
    let mut failures = Vec::new();
    let mut serial_bytes: Option<Vec<u8>> = None;

    for (tag, cache_mode, check_mode, jobs) in [
        ("storeless-j1", "off", "off", "1"),
        ("storeless-j2", "off", "on", "2"),
        ("storeless-j4", "off", "on", "4"),
        ("cached-verify-j2", "on", "verify", "2"),
    ] {
        let exe_dir = directory.join(format!("out-{tag}"));
        std::fs::create_dir_all(&exe_dir).unwrap();
        let exe = exe_dir.join("out");
        let exe_str = exe.to_string_lossy().into_owned();
        let cache = directory.join(format!("cache-{tag}"));
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&cache).unwrap();

        let args = [
            "build",
            "--target",
            "x86_64-linux",
            "--tests",
            "--reached-only",
            "--checked-bounds",
            proj_str.as_str(),
            "-o",
            exe_str.as_str(),
        ];
        let mut cmd = kept_command(&args, &cache, jobs, check_mode, true);
        cmd.env("LSC_BUILD_CACHE", cache_mode);
        cmd.env("LSC_SERVER", "off");
        if cache_mode == "off" {
            cmd.env_remove("HOME").env_remove("XDG_CACHE_HOME");
        }
        let out = cpu_limit::run_group(&mut cmd, CHECK_LIMIT)
            .unwrap_or_else(|error| panic!("lsc {args:?} ({tag}) {error}"));
        if !out.status.success() {
            failures.push(format!("{tag} failed:\n{}", printed(&out)));
            continue;
        }
        let bytes = std::fs::read(&exe).ok();
        if bytes.is_none() {
            failures.push(format!("{tag} wrote no executable"));
            continue;
        }
        if tag == "storeless-j1" {
            serial_bytes = bytes;
        } else {
            if bytes != serial_bytes {
                failures.push(format!("{tag}: ELF bytes differ from storeless-j1"));
            }
            let err = text(&out.stderr);
            if !err.contains("check test main: 1 run not queued") {
                failures.push(format!("{tag}: missing `check test main: 1 run not queued`:\n{err}"));
            }
            let line = jobs_line(&out);
            if line.is_empty() {
                failures.push(format!("{tag}: missing `check jobs:` summary:\n{err}"));
            } else {
                if !line.contains(", 0 checked again") {
                    failures.push(format!("{tag}: expected `0 checked again`, got:\n{line}"));
                }
                let merged = line.split(" merged, ").next().map(merged_in).unwrap_or(0);
                if merged == 0 {
                    failures.push(format!("{tag}: expected merged > 0, got:\n{line}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// On a warm cached `--tests` build where only the root module's non-test
/// body changes (while an imported module's run hits between the tests run
/// and the root non-test run), the root non-test run misses with
/// `counts.first < 0` and enters the single-run `pieces` loop. With
/// `LSC_CHECK_RUN_MAX=2`, `checkRunsCut` isolates `testMain`'s `main` into
/// its own tail piece, workers check and merge every preceding piece, and the
/// `pieces` log explicitly names the serial tail (`checked serially: a test
/// build's written main`) with no `checked again` and byte-identical ELFs
/// against `LSC_CHECK_JOBS=1` (both under `on` and `verify`).
#[test]
fn warm_test_build_pieces_skip_queuing_test_main() {
    let directory = scratch("warm-test-pieces");
    let mut failures = Vec::new();

    let write_proj = |proj: &Path, body: &str| {
        std::fs::create_dir_all(proj.join("helper")).unwrap();
        std::fs::write(
            proj.join("helper/helper.lsc"),
            r#"pub struct Boxed:
  a: int
  b: int

pub fn bump(x: Boxed) -> Boxed:
  Boxed(...x, a: x.a.add(1, saturate))

pub fn plusOne(n: int) -> int:
  n.add(1, saturate)
"#,
        )
        .unwrap();
        std::fs::write(
            proj.join("pkg.lsc"),
            format!(
                r#"import helper

pub error struct Fail:
  message: str

pub fn checkEq(got: int, want: int) -> null | Fail:
  if got != want: return Fail(message: "mismatch")
  null

pub fn f1() -> int:
  {body}

pub fn f2() -> int:
  f1().add(1, saturate)

pub fn f3() -> int:
  f2().add(1, saturate)

pub fn f4() -> int:
  f3().add(1, saturate)

pub fn bumped(a: int, b: int) -> int:
  helper.plusOne(helper.bump(helper.Boxed(a: a, b: b)).a).add(f4(), saturate)
"#
            ),
        )
        .unwrap();
        std::fs::write(
            proj.join("pkg.test.lsc"),
            r#"describe "pkg":
  it "bumps":
    checkEq(bumped(1, 2), 7)!
  it "checks":
    checkEq(bumped(3, 4), 9)!
"#,
        )
        .unwrap();
    };

    let mut serial_bytes: Option<Vec<u8>> = None;
    for (tag, jobs, mode, log) in
        [("serial", "1", "on", false), ("pieces-on", "4", "on", true), ("pieces-verify", "4", "verify", true)]
    {
        let proj = directory.join(format!("proj-{tag}"));
        let cache = directory.join(format!("cache-{tag}"));
        let out_dir = directory.join(format!("out-{tag}"));
        let _ = std::fs::remove_dir_all(&proj);
        let _ = std::fs::remove_dir_all(&cache);
        let _ = std::fs::remove_dir_all(&out_dir);
        std::fs::create_dir_all(&out_dir).unwrap();
        let exe = out_dir.join("out");
        let exe_str = exe.to_string_lossy().into_owned();
        let args = [
            "build",
            "--target",
            "x86_64-linux",
            "--tests",
            "--reached-only",
            "--checked-bounds",
            ".",
            "-o",
            exe_str.as_str(),
        ];

        write_proj(&proj, "1");
        let cold = lsc_pieces(&proj, &args, &cache, jobs, "on", false);
        if !cold.status.success() {
            failures.push(format!("{tag} cold build failed:\n{}", printed(&cold)));
            continue;
        }
        let _ = std::fs::remove_file(&exe);

        write_proj(&proj, "let v = 1\n  v");
        let warm = lsc_pieces(&proj, &args, &cache, jobs, mode, log);
        if !warm.status.success() {
            failures.push(format!("{tag} warm build failed:\n{}", printed(&warm)));
            continue;
        }
        let bytes = std::fs::read(&exe).ok();
        if bytes.is_none() {
            failures.push(format!("{tag} warm build wrote no executable"));
            continue;
        }
        if tag == "serial" {
            serial_bytes = bytes;
        } else {
            if bytes != serial_bytes {
                failures.push(format!("{tag}: warm ELF bytes differ from serial"));
            }
            let err = text(&warm.stderr);
            let pieces_line = err.lines().find(|line| line.contains(": check pieces of ")).unwrap_or("");
            if pieces_line.is_empty() {
                failures.push(format!("{tag}: missing `check pieces of ` log line:\n{err}"));
            } else {
                if !pieces_line.contains("checked serially: a test build's written main") {
                    failures
                        .push(format!("{tag}: pieces line missing serial test-main reason:\n{pieces_line}"));
                }
                if pieces_line.contains("checked again") {
                    failures
                        .push(format!("{tag}: pieces line unexpectedly rechecked a piece:\n{pieces_line}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// On a cold cached `--tests` build (`LSC_BUILD_CACHE=on`, `LSC_CHECK_JOBS=2|4`,
/// `LSC_CHECK_RUN_MAX=2`), the job loop starts immediately (`counts.first >= 0`)
/// with a full `LSC_CHECK_JOBS` worker pool for 4 later helper runs and skips
/// queuing the run holding `testMain`'s `main` (`check test main: 1 run not
/// queued`). That run still enters the `pieces` loop through the shared worker
/// pool so its sibling functions run in parallel while total live check workers
/// stay strictly `<= LSC_CHECK_JOBS` (`(M live)`), later runs are fed before
/// the serial `main` tail (`check test main: fed 4 later runs before serial
/// check`), only the isolated `main` tail piece runs serially (`checked
/// serially: a test build's written main`), with zero `checked again` and
/// byte-identical ELFs vs `LSC_CHECK_JOBS=1` under both `on` and `verify`.
#[test]
fn cold_cached_test_build_pieces_siblings_of_test_main() {
    let directory = scratch("cold-test-pieces");
    let mut failures = Vec::new();

    let proj = directory.join("proj");
    let _ = std::fs::remove_dir_all(&proj);
    for (dir, body) in [
        (
            "h1",
            r#"pub struct Boxed:
  a: int
  b: int

pub fn bump(x: Boxed) -> Boxed:
  Boxed(...x, a: x.a.add(1, saturate))
"#,
        ),
        (
            "h2",
            r#"pub fn plusOne(n: int) -> int:
  n.add(1, saturate)
"#,
        ),
        (
            "h3",
            r#"pub fn plusTwo(n: int) -> int:
  n.add(2, saturate)
"#,
        ),
        (
            "h4",
            r#"pub fn plusThree(n: int) -> int:
  n.add(3, saturate)
"#,
        ),
        (
            "h5",
            r#"pub fn plusFour(n: int) -> int:
  n.add(4, saturate)
"#,
        ),
    ] {
        std::fs::create_dir_all(proj.join(dir)).unwrap();
        std::fs::write(proj.join(dir).join(format!("{dir}.lsc")), body).unwrap();
    }
    std::fs::write(
        proj.join("pkg.lsc"),
        r#"import h1
import h2
import h3
import h4
import h5

pub error struct Fail:
  message: str

pub fn checkEq(got: int, want: int) -> null | Fail:
  if got != want: return Fail(message: "mismatch")
  null

pub fn f1() -> int:
  1

pub fn f2() -> int:
  f1().add(1, saturate)

pub fn f3() -> int:
  f2().add(1, saturate)

pub fn f4() -> int:
  f3().add(1, saturate)

pub fn bumped(a: int, b: int) -> int:
  h5.plusFour(h4.plusThree(h3.plusTwo(h2.plusOne(h1.bump(h1.Boxed(a: a, b: b)).a)))).add(f4(), saturate)
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("pkg.test.lsc"),
        r#"describe "pkg":
  it "bumps":
    checkEq(bumped(1, 2), 16)!
  it "checks":
    checkEq(bumped(3, 4), 18)!
"#,
    )
    .unwrap();

    let mut serial_bytes: Option<Vec<u8>> = None;
    for (tag, jobs, mode, log) in [
        ("serial", "1", "on", false),
        ("cold-pieces-j2", "2", "on", true),
        ("cold-pieces-on", "4", "on", true),
        ("cold-pieces-verify", "4", "verify", true),
    ] {
        let cache = directory.join(format!("cache-{tag}"));
        let out_dir = directory.join(format!("out-{tag}"));
        let _ = std::fs::remove_dir_all(&cache);
        let _ = std::fs::remove_dir_all(&out_dir);
        std::fs::create_dir_all(&out_dir).unwrap();
        let exe = out_dir.join("out");
        let exe_str = exe.to_string_lossy().into_owned();
        let args = [
            "build",
            "--target",
            "x86_64-linux",
            "--tests",
            "--reached-only",
            "--checked-bounds",
            ".",
            "-o",
            exe_str.as_str(),
        ];

        let cold = lsc_pieces(&proj, &args, &cache, jobs, mode, log);
        if !cold.status.success() {
            failures.push(format!("{tag} cold build failed:\n{}", printed(&cold)));
            continue;
        }
        let bytes = std::fs::read(&exe).ok();
        if bytes.is_none() {
            failures.push(format!("{tag} cold build wrote no executable"));
            continue;
        }
        if tag == "serial" {
            serial_bytes = bytes;
        } else {
            if bytes != serial_bytes {
                failures.push(format!("{tag}: cold ELF bytes differ from serial"));
            }
            let err = text(&cold.stderr);
            if !err.contains("check test main: 1 run not queued") {
                failures.push(format!("{tag}: missing `check test main: 1 run not queued`:\n{err}"));
            }
            let max_jobs: usize = jobs.parse().unwrap();
            let fed_count = err.lines().find_map(|line| {
                line.split("check test main: fed ")
                    .nth(1)
                    .and_then(|s| s.split(" later runs before serial check of ").next())
                    .and_then(|s| s.parse::<usize>().ok())
            });
            match fed_count {
                Some(n) if n >= max_jobs => {}
                _ => failures.push(format!(
                    "{tag}: expected at least {max_jobs} later runs fed before serial check:\n{err}"
                )),
            }
            let pieces_line = err.lines().find(|line| line.contains(": check pieces of ")).unwrap_or("");
            if pieces_line.is_empty() {
                failures.push(format!("{tag}: missing `check pieces of ` log line:\n{err}"));
            } else {
                if !pieces_line.contains("checked serially: a test build's written main") {
                    failures
                        .push(format!("{tag}: pieces line missing serial test-main reason:\n{pieces_line}"));
                }
                if pieces_line.contains("checked again") {
                    failures
                        .push(format!("{tag}: pieces line unexpectedly rechecked a piece:\n{pieces_line}"));
                }
                let piece_workers = pieces_line
                    .split(" pieces by ")
                    .nth(1)
                    .and_then(|s| s.split(" workers").next())
                    .and_then(|s| s.parse::<usize>().ok());
                let live_workers = pieces_line
                    .split(" ms (")
                    .nth(1)
                    .and_then(|s| s.split(" live workers)").next())
                    .and_then(|s| s.parse::<usize>().ok());
                match live_workers {
                    Some(live) if live >= 1 && live <= max_jobs => match piece_workers {
                        Some(n) if n >= 1 && n <= live => {}
                        _ => failures
                            .push(format!("{tag}: expected 1..={live} piece workers in:\n{pieces_line}")),
                    },
                    _ => failures.push(format!(
                        "{tag}: expected 1..={max_jobs} total live check workers in:\n{pieces_line}"
                    )),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// On a cold cached `--tests` build where the test-main run is short enough
/// (`<= run_max`) to run serially without piecing, later runs are still fed to
/// `job_work` before the serial check of that run starts (not held back until
/// the next run's turn), verified both on a passing build and on a build whose
/// serial test-main run fails before the loop ever reaches run 1.
#[test]
fn cold_cached_serial_test_main_feeds_later_runs() {
    let directory = scratch("cold-serial-test-main-feed");
    let mut failures = Vec::new();

    let proj = directory.join("proj");
    let _ = std::fs::remove_dir_all(&proj);
    for (dir, body) in [
        ("h1", "pub fn a() -> int:\n  1\n"),
        ("h2", "pub fn b() -> int:\n  2\n"),
        ("h3", "pub fn c() -> int:\n  3\n"),
        ("h4", "pub fn d() -> int:\n  4\n"),
    ] {
        std::fs::create_dir_all(proj.join(dir)).unwrap();
        std::fs::write(proj.join(dir).join(format!("{dir}.lsc")), body).unwrap();
    }
    std::fs::write(
        proj.join("pkg.lsc"),
        r#"import h1
import h2
import h3
import h4

pub error struct Fail:
  message: str

pub fn checkEq(got: int, want: int) -> null | Fail:
  if got != want: return Fail(message: "mismatch")
  null

pub fn sum() -> int:
  h1.a().add(h2.b(), saturate).add(h3.c(), saturate).add(h4.d(), saturate)
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("pkg.test.lsc"),
        r#"describe "pkg":
  it "sums":
    checkEq(sum(), 10)!
"#,
    )
    .unwrap();

    let mut serial_bytes: Option<Vec<u8>> = None;
    for (tag, jobs, log) in [("serial", "1", false), ("cold-serial-j2", "2", true)] {
        let cache = directory.join(format!("cache-{tag}"));
        let out_dir = directory.join(format!("out-{tag}"));
        let _ = std::fs::remove_dir_all(&cache);
        let _ = std::fs::remove_dir_all(&out_dir);
        std::fs::create_dir_all(&out_dir).unwrap();
        let exe = out_dir.join("out");
        let exe_str = exe.to_string_lossy().into_owned();
        let args = [
            "build",
            "--target",
            "x86_64-linux",
            "--tests",
            "--reached-only",
            "--checked-bounds",
            ".",
            "-o",
            exe_str.as_str(),
        ];
        let cold =
            check_jobs_common::lsc_in_mode(&proj, &args, &cache, jobs, log, Duration::from_secs(600), "on");
        if !cold.status.success() {
            failures.push(format!("{tag} build failed:\n{}", printed(&cold)));
            continue;
        }
        let bytes = std::fs::read(&exe).ok();
        if tag == "serial" {
            serial_bytes = bytes;
        } else {
            if bytes != serial_bytes {
                failures.push(format!("{tag}: ELF bytes differ from serial"));
            }
            let err = text(&cold.stderr);
            if !err.contains("check test main: 1 run not queued") {
                failures.push(format!("{tag}: missing `check test main: 1 run not queued`:\n{err}"));
            }
            if err.contains(": check pieces of ") {
                failures.push(format!("{tag}: short test-main run unexpectedly pieced:\n{err}"));
            }
            let fed_count = err.lines().find_map(|line| {
                line.split("check test main: fed ")
                    .nth(1)
                    .and_then(|s| s.split(" later runs before serial check of ").next())
                    .and_then(|s| s.parse::<usize>().ok())
            });
            match fed_count {
                Some(n) if n >= 2 => {
                    let expected_merged = format!("{n} merged, 0 checked again");
                    if !err.contains(&expected_merged) {
                        failures.push(format!("{tag}: expected `{expected_merged}`:\n{err}"));
                    }
                }
                _ => failures.push(format!(
                    "{tag}: short serial test-main run did not feed >= 2 later runs before serial check:\n{err}"
                )),
            }
        }
    }

    // Failing serial run 0: prove later runs are fed BEFORE run 0's serial check
    // runs and fails (so run 1 is never reached, yet the feed already happened).
    std::fs::write(
        proj.join("pkg.test.lsc"),
        r#"describe "pkg":
  it "fails":
    checkEq(sum(), "wrong")!
"#,
    )
    .unwrap();
    let fail_cache = directory.join("cache-fail");
    let fail_out = directory.join("out-fail");
    let _ = std::fs::remove_dir_all(&fail_cache);
    let _ = std::fs::remove_dir_all(&fail_out);
    std::fs::create_dir_all(&fail_out).unwrap();
    let fail_exe = fail_out.join("out");
    let fail_exe_str = fail_exe.to_string_lossy().into_owned();
    let fail_args = [
        "build",
        "--target",
        "x86_64-linux",
        "--tests",
        "--reached-only",
        "--checked-bounds",
        ".",
        "-o",
        fail_exe_str.as_str(),
    ];
    let fail = check_jobs_common::lsc_in_mode(
        &proj,
        &fail_args,
        &fail_cache,
        "2",
        true,
        Duration::from_secs(600),
        "on",
    );
    if fail.status.success() {
        failures.push("failing serial test-main build unexpectedly succeeded".to_string());
    } else {
        let err = text(&fail.stderr);
        let fed_pos = err.find("check test main: fed ").and_then(|p| {
            let tail = &err[p + "check test main: fed ".len()..];
            let n = tail.split(" later runs before serial check of ").next()?.parse::<usize>().ok()?;
            (n >= 2).then_some(p)
        });
        let stop_pos = err.find("check jobs: stopped at run 0");
        match (fed_pos, stop_pos) {
            (Some(f), Some(s)) if f < s => {}
            _ => failures.push(format!(
                "failing run 0 did not feed later runs before stopping in serial check:\n{err}"
            )),
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
