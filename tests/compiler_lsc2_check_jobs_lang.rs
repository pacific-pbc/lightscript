//! lsc2's body check in parallel jobs (compiler/lsc2/check_cache.lsc,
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
//! 2. lsc2 itself (compiler/lsc2), and the program that runs its tests,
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
//! build of lsc2 without it, on the gate's repository programs at 4 jobs,
//! and `lsc test compiler/lsc2`): the started-task check, with the
//! guess forced either way, fails verify here; check 1.1, check 1.2, a key
//! an earlier run wrote, a tracked read, check 1.3 and a failed job fail
//! compiler/lsc2/check_cache.test.lsc. No valid program reaches the first
//! four, and the merge checks the last two again for another reason too: a
//! job that fails is unclean, and a loud one writes no delta to read back.

#[path = "support/check_jobs.rs"]
mod check_jobs_common;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use check_jobs_common::{
    CHECK_LIMIT, Candidate, Counts, JOBS, LSC2_LIMIT, check_env, check_failures, differences, gate,
    jobs_line, lsc2_in, merged_in, printed, root, scratch, text,
};
use shared_lsc2::{cpu_limit, lsc2};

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

/// lsc2 run in the repository with `args`, with no stdin, an empty cache in
/// `cache`, and the check cache's switches cleared: `way` is a job count,
/// checked under `verify`, or `off`, the build cache off. With `log`, the
/// caches log (`LSC_BUILD_CACHE_LOG=1`).
fn lsc2_with(args: &[&str], cache: &Path, way: &str, log: bool, limit: Duration) -> Output {
    lsc2_in(&root(), args, cache, way, log, limit)
}

/// Part 2: lsc2 itself, and the program that runs its tests. The gate's
/// only: the largest program here, whose checks under verify would cost
/// the suite more than the rest of it.
#[test]
fn lsc2_checked_as_jobs_matches() {
    if !gate() {
        eprintln!("lsc2: the gate's only (LSC_Q3_GATE=1), so nothing is checked");
        return;
    }
    let directory = scratch("lsc2");
    let counts = Counts::default();
    let mut failures = Vec::new();
    for flag in ["--dev", "--tests"] {
        let candidate = Candidate { flag, path: "compiler/lsc2".to_string() };
        failures.extend(check_failures(&root(), &candidate, &directory, LSC2_LIMIT, &counts, "verify"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    eprintln!("lsc2: {}", counts.shown());
    assert!(counts.merged() > 0, "lsc2 merged no run: {}", counts.shown());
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
        let off = lsc2_with(
            &["build", path, "-o", off_exe.to_str().unwrap()],
            &directory.join("cache-off"),
            "off",
            false,
            CHECK_LIMIT,
        );
        for jobs in &JOBS[1..] {
            let exe = directory.join(format!("jobs-{jobs}/p{index}"));
            let built = lsc2_with(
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
                lsc2_with(&["check", "--dev", path], &directory.join("cache"), jobs, true, CHECK_LIMIT);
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
    let before = top_names(&root());
    let mut failures = Vec::new();
    for program in ["tests/check_jobs/held-apart/main.lsc", "tests/check_jobs/env-apart/main.lsc"] {
        for args in [vec!["check", program], vec!["fix", "--check", program]] {
            let serial = lsc2_kept(&args, &directory.join("serial"), "1", "off", false);
            for (jobs, mode) in [("4", "off"), ("16", "off"), ("4", "on")] {
                let cache = directory.join(format!("jobs-{jobs}-{mode}"));
                let out = lsc2_kept(&args, &cache, jobs, mode, false);
                if out.status.code() != serial.status.code()
                    || out.stdout != serial.stdout
                    || out.stderr != serial.stderr
                {
                    failures.push(format!(
                        "lsc2 {args:?} at {jobs} jobs, cache {mode}, differs from the serial loop:\n{}\nserial:\n{}",
                        printed(&out),
                        printed(&serial)
                    ));
                }
                if mode == "off" && std::fs::read_dir(&cache).map(|mut d| d.next().is_some()).unwrap_or(false)
                {
                    failures.push(format!(
                        "lsc2 {args:?} at {jobs} jobs with no store wrote into its cache home"
                    ));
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
    let kept_log = lsc2_kept(
        &["check", "tests/check_jobs/held-apart/main.lsc"],
        &directory.join("kept-log"),
        "4",
        "on",
        true,
    );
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
    let held = "tests/check_jobs/held-apart/main.lsc";
    for (mode, want) in [("off", 0), ("on", 0), ("verify", 1)] {
        let out = lsc2_kept(&["check", held], &directory.join(format!("log-{mode}")), "4", mode, true);
        let again = text(&out.stderr).matches("check refused: checked again serially").count();
        if again != want {
            failures.push(format!(
                "lsc2 check {held} at 4 jobs, cache {mode}: {again} second checks, not {want}:\n{}",
                printed(&out)
            ));
        }
    }
    let after = top_names(&root());
    if before != after {
        failures.push(format!("the checks changed the working folder: {before:?} -> {after:?}"));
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

/// `lsc2_kept` with `LSC_CHECK_RUN_MAX` set: the most functions a
/// storeless job's run holds.
/// With `log`, the caches log (`LSC_BUILD_CACHE_LOG=1`), whose `check jobs:
/// N runs` line shows the cut.
fn lsc2_cut(args: &[&str], cache: &Path, jobs: &str, run_max: &str, log: bool) -> Output {
    let _ = std::fs::remove_dir_all(cache);
    std::fs::create_dir_all(cache).unwrap();
    let mut command = kept_command(args, cache, jobs, "off", log);
    command.env("LSC_CHECK_RUN_MAX", run_max);
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc2 {args:?} ({jobs} jobs, runs of {run_max}) {error}"))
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
            let serial = lsc2_kept(&args, &directory.join("serial"), "1", "off", false);
            for run_max in ["1", "2", "3", "64"] {
                let cache = directory.join(format!("cut-{run_max}"));
                let out = lsc2_cut(&args, &cache, "4", run_max, false);
                if out.status.code() != serial.status.code()
                    || out.stdout != serial.stdout
                    || out.stderr != serial.stderr
                {
                    failures.push(format!(
                        "lsc2 {args:?} at 4 jobs, runs of at most {run_max}, differs from the serial loop:\n{}\nserial:\n{}",
                        printed(&out),
                        printed(&serial)
                    ));
                }
                if std::fs::read_dir(&cache).map(|mut d| d.next().is_some()).unwrap_or(false) {
                    failures.push(format!(
                        "lsc2 {args:?} with runs of {run_max} and no store wrote into its cache home"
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
    let serial = lsc2_kept(&["check", tail], &directory.join("serial"), "1", "off", false);
    let said = printed(&serial);
    if !said.contains("cut-tail/a/a.lsc:") || !said.contains("expected `int`, found `str`") {
        failures.push(format!("the serial check of {tail} does not report `a.seven`'s error:\n{said}"));
    }
    let runs_at = |run_max: &str| -> Option<u64> {
        let out = lsc2_cut(&["check", tail], &directory.join("log"), "4", run_max, true);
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
    let stopped = lsc2_cut(&["check", tail], &directory.join("log"), "4", "2", true);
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

/// lsc2 run in the repository with `args`, `LSC_CHECK_JOBS=jobs` and
/// `LSC_CHECK_CACHE=mode`, with an empty cache home at `cache` (made
/// first, so that a write into it shows), no stdin and the other cache
/// switches cleared; with `log`, the caches log (`LSC_BUILD_CACHE_LOG=1`).
fn lsc2_kept(args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Output {
    let _ = std::fs::remove_dir_all(cache);
    std::fs::create_dir_all(cache).unwrap();
    let mut command = kept_command(args, cache, jobs, mode, log);
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc2 {args:?} ({jobs} jobs, cache {mode}) {error}"))
}

/// `lsc2_kept`'s and `lsc2_cut`'s command: lsc2 in the repository with
/// `args`, from the empty environment every lsc2 run here starts from
/// (`check_env`), but with `HOME` and `TMPDIR` at a folder beside the
/// cache home `cache`, not in it, since their tests read whether anything
/// was written into the cache home.
fn kept_command(args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Command {
    let tmp = PathBuf::from(format!("{}-tmp", cache.display()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut command = Command::new(lsc2());
    command.current_dir(root()).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(&root(), cache, jobs, log, mode) {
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
        "import m\n\nfn main[log, task]():\n  two <= m.f2()\n  _ <= log.out(m.f1() + two + m.f3() + m.f4() + m.f5() + m.f6() + m.f7() + m.f8())\n"
    } else {
        "import m\n\nfn main[log]():\n  _ <= log.out(m.f1() + m.f2() + m.f3() + m.f4() + m.f5() + m.f6() + m.f7() + m.f8())\n"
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

/// lsc2 with `args` in `dir`, with the check cache in `mode` and its store
/// at `cache` (kept between calls), `LSC_CHECK_JOBS=jobs` and runs of at
/// most two functions (`LSC_CHECK_RUN_MAX`); with `log`, the caches log.
fn lsc2_pieces(dir: &Path, args: &[&str], cache: &Path, jobs: &str, mode: &str, log: bool) -> Output {
    std::fs::create_dir_all(cache).unwrap();
    std::fs::create_dir_all(cache.join("tmp")).unwrap();
    let mut command = Command::new(lsc2());
    command.current_dir(dir).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(dir, cache, jobs, log, mode) {
        command.env(name, value);
    }
    command.env("LSC_CHECK_RUN_MAX", "2");
    cpu_limit::run_group(&mut command, Duration::from_secs(600))
        .unwrap_or_else(|error| panic!("lsc2 {args:?} in {} ({jobs} jobs) {error}", dir.display()))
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
            let warm = lsc2_pieces(&dir, &args, &cache, jobs, mode, false);
            assert!(warm.status.success(), "the warm {command} of {tag} failed:\n{}", printed(&warm));
            let _ = std::fs::remove_file(&out);
            pieces_program(&dir, five, early_task);
            let output = lsc2_pieces(&dir, &args, &cache, jobs, mode, log);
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
            "import m\nimport n\n\nfn main[log]():\n  _ <= log.out(m.a() + m.b() + n.c() + n.d() + tail())\n\nfn tail() -> str:\n  \"t\"\n",
        ),
        (
            "check-end",
            "pub fn c() -> str:\n  \"c\"\n\npub fn d() -> str:\n  \"d\"\n",
            "import m\nimport n\n\nfn work() -> int:\n  1\n\nfn main[log, task]():\n  h = task work()\n  _ <= log.out(m.a() + m.b() + n.c() + n.d())\n",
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
            let mut command = Command::new(lsc2());
            command.current_dir(&program).stdin(Stdio::null()).env_clear().args(["check", "main.lsc"]);
            for (key, value) in check_env(&program, &cache, jobs, log, "on") {
                command.env(key, value);
            }
            cpu_limit::run_group(&mut command, Duration::from_secs(600))
                .unwrap_or_else(|error| panic!("lsc2 check {name} ({jobs} jobs) {error}"))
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
        format!("import m\nimport n\n\nfn main[log]():\n  _ <= log.out(m.a() + m.b() + n.c() + n.d() + \"{tag}\")\n"),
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
            let mut command = Command::new(lsc2());
            command.current_dir(&program).stdin(Stdio::null()).env_clear().args(["check", "main.lsc"]);
            for (key, value) in check_env(&program, &cache, "4", log, mode) {
                command.env(key, value);
            }
            if !hook.is_empty() {
                command.env("LSC_TEST_CHECK_VERIFY", hook);
            }
            cpu_limit::run_group(&mut command, Duration::from_secs(600))
                .unwrap_or_else(|error| panic!("lsc2 check ({tag}) {error}"))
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
