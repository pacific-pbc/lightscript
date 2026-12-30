//! What the check-jobs tests (the corpus, part 1 and the
//! machinery that skips it) and tests/compiler_lsc_check_jobs_lang.rs (the
//! language tests, parts 2 to 6) share: the environment an lsc check runs
//! in, the comparison of its jobs' check against the serial one, and the
//! limits and job counts both use. Both test files include it with
//! `#[path]`; each uses part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use crate::shared_lsc::{cpu_limit, lsc};

/// The job counts the gate checks each program at: 1 checks the loop as
/// without jobs; 2, 4 and 16 check its runs as jobs.
pub const JOBS: [&str; 4] = ["1", "2", "4", "16"];

/// The job counts the suite checks part 1's sample at.
pub const SUITE_JOBS: [&str; 2] = ["1", "16"];

/// The job counts a pull's run checks part 1's sample at (part 2 is the
/// gate's only; `LSC_CI_RUN` is
/// `branch`): 16 alone. The check at
/// 1 job was 39% of a corpus shard, and its history (the check-jobs tests' commits,
/// the issues and CI's flake record, Nov 22 2026) shows no failure that
/// it found and 16 jobs did not; main's runs, trains and candidates still
/// check at 1 job, so a fault only it shows still fails within minutes of
/// landing (a call made on Nov 22, 3:57 AM ET).
pub const BRANCH_JOBS: [&str; 1] = ["16"];

/// Whether this is a pull's run in CI (`LSC_CI_RUN=branch`); a test
/// run outside CI has no LSC_CI_RUN, and checks as main's run does.
pub fn branch_run() -> bool {
    std::env::var_os("LSC_CI_RUN").is_some_and(|value| value == "branch")
}

/// Whether this run is the gate (`LSC_Q3_GATE=1`), not the suite's.
pub fn gate() -> bool {
    std::env::var_os("LSC_Q3_GATE").is_some_and(|value| value == "1")
}

/// The job counts parts 1, 2 and 7 check at: the gate's, a pull's run's in
/// CI (`BRANCH_JOBS`), or the suite's.
pub fn job_counts() -> &'static [&'static str] {
    if gate() {
        &JOBS
    } else if branch_run() {
        &BRANCH_JOBS
    } else {
        &SUITE_JOBS
    }
}

/// The CPU time one check of a corpus program may take, the jobs' threads
/// and verify's second loop included; it bounds part 3's builds and part
/// 4's checks too. At least `cpu_limit::LOADED_SMT_FACTOR` times
/// `QUIET_LARGEST_CHECK` (`the_check_limit_leaves_room_on_a_loaded_smt_host`):
/// 810 s is about 8.4 times the 96 s the costliest check takes alone, the
/// room 540 s gave the 64 s measured on Nov 11. On a CI host under our CI's
/// load such checks took 300 s and more, at least 4.7 times those 64 s, past
/// compiler_lsc_gaps' builds' about 4, so this keeps more room than the
/// factor alone gives. The harm it prevents: a check that spins without
/// end would hold its shard's pool slot, and the run, until nextest's own
/// timeout. When it is hit, that lsc run is stopped and its test fails,
/// naming the program, its job count and the CPU time it took; nothing
/// else is stopped.
pub const CHECK_LIMIT: Duration = Duration::from_secs(810);

/// The CPU workers each lsc run here has (`LSC_CPU_WORKERS`): 16, the most
/// jobs a check runs at (`JOBS`), so each job has a thread of its own, as
/// in the 16-CPU scope of `QUIET_LARGEST_CHECK`'s Nov 11 measurement.
/// Unset, lsc takes a worker per CPU, and its CPU time grows with them:
/// on a PR build host (256 CPUs) the check of a large tool program took
/// 164.5 s of CPU then, 78.9 s at 16 and 68.5 s at 2 (Nov 20 2026). CI's
/// steps have no CPU quota, so an unset count there grows with the host.
pub const CHECK_CPU_WORKERS: &str = "16";

/// The CPU time one check or build of lsc itself may take.
pub const LSC_LIMIT: Duration = Duration::from_secs(1800);

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test's files.
pub fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-check-jobs")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// One check of parts 1, 2 or 7: `lsc check <flag> <path>`, in its tree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Candidate {
    pub flag: &'static str,
    pub path: String,
}

/// `lsc_with` run in `tree`.
pub fn lsc_in(tree: &Path, args: &[&str], cache: &Path, way: &str, log: bool, limit: Duration) -> Output {
    lsc_in_mode(tree, args, cache, way, log, limit, "verify")
}

/// `lsc_in` with the check cache's mode for a job count `way`: `verify`,
/// as every check here takes (part 1 in the check-jobs tests
/// takes `on` on a pull's run).
pub fn lsc_in_mode(
    tree: &Path,
    args: &[&str],
    cache: &Path,
    way: &str,
    log: bool,
    limit: Duration,
    mode: &str,
) -> Output {
    let _ = std::fs::remove_dir_all(cache);
    std::fs::create_dir_all(cache.join("tmp")).unwrap();
    let mut command = Command::new(lsc());
    command.current_dir(tree).stdin(Stdio::null()).env_clear().args(args);
    for (name, value) in check_env(tree, cache, way, log, mode) {
        command.env(name, value);
    }
    let output = cpu_limit::run_group(&mut command, limit)
        .unwrap_or_else(|error| panic!("lsc {args:?} ({way}) {error}"));
    let _ = std::fs::remove_dir_all(cache);
    output
}

/// The whole environment of an lsc run here, which starts from an empty
/// one: the corpus key of the check-jobs tests holds this
/// list less `TIMINGS_VARS`, which change only where a
/// check's timings record goes, so no other variable lsc reads can change
/// a check the key doesn't see. Its paths are under the run's `cache` folder or
/// the fixed `PATH`; `XDG_CACHE_HOME` is the empty cache a check starts
/// with. `LSC_CPU_WORKERS` is `CHECK_CPU_WORKERS`, not the test process's,
/// which a host reservation sets to two (tests/support/pick_jobs.rs).
/// The logs .cargo/config.toml's `[env]` turns off for every test stay off
/// (`LSC_FIX_LOG`, `LSC_LOAD_WARNING`; `LSC_DIAGNOSTICS_LOG`), and so does
/// a failed check's own `lsc fix` (`LSC_FIX`), which
/// would rewrite tests/check_jobs' programs in place, and the
/// timings log (`TIMINGS_VARS`) is the test process's, so a run CI's
/// timings sample picks still records these checks.
/// `way` is a job count, checked under `mode`, or `off`, the build cache
/// off; `log` turns the caches' log on.
pub fn check_env(tree: &Path, cache: &Path, way: &str, log: bool, mode: &str) -> Vec<(String, String)> {
    let shown = |path: &Path| path.to_string_lossy().into_owned();
    let mut env = vec![
        ("HOME".to_string(), shown(cache)),
        ("LSC_CPU_WORKERS".to_string(), CHECK_CPU_WORKERS.to_string()),
        ("LSC_DIAGNOSTICS_LOG".to_string(), "off".to_string()),
        ("LSC_FIX".to_string(), "off".to_string()),
        ("LSC_FIX_LOG".to_string(), "off".to_string()),
        ("LSC_LOAD_WARNING".to_string(), "off".to_string()),
        ("PATH".to_string(), CHECK_PATH.to_string()),
        ("PWD".to_string(), shown(tree)),
        ("TMPDIR".to_string(), shown(&cache.join("tmp"))),
        ("XDG_CACHE_HOME".to_string(), shown(cache)),
    ];
    for name in TIMINGS_VARS {
        if let Some(value) = std::env::var_os(name) {
            env.push((name.to_string(), value.to_string_lossy().into_owned()));
        }
    }
    if log {
        env.push(("LSC_BUILD_CACHE_LOG".to_string(), "1".to_string()));
    }
    if way == "off" {
        // A build without the build cache checks in jobs too
        // (build_cache.lsc, `buildCheckWithoutStore`), so the cache-off
        // build every comparison here takes as its reference is held to
        // the serial loop.
        env.push(("LSC_BUILD_CACHE".to_string(), "off".to_string()));
        env.push(("LSC_CHECK_JOBS".to_string(), "1".to_string()));
    } else {
        env.push(("LSC_CHECK_CACHE".to_string(), mode.to_string()));
        env.push(("LSC_CHECK_JOBS".to_string(), way.to_string()));
    }
    env.sort();
    env
}

/// The timings log's variables, which a check takes from the test process
/// (`check_env`): `LSC_TIMINGS_LOG` is `off` from .cargo/config.toml or
/// the file CI's timings sample names, which also sets
/// `LSC_TIMINGS_LOG_MAX_BYTES`. The corpus key in the check-jobs tests leaves them out:
/// where a check's timings record goes changes nothing
/// it checks, and the sample picks about one run in 20.
pub const TIMINGS_VARS: [&str; 2] = ["LSC_TIMINGS_LOG", "LSC_TIMINGS_LOG_MAX_BYTES"];

/// The `PATH` every lsc run here has (`check_env`).
pub const CHECK_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What a check or build printed on stderr itself, without the caches' log
/// lines.
pub fn printed(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .filter(|line| !line.starts_with("lsc check: ") && !line.starts_with("lsc build: "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// How `jobs`, a run at a job count, differs from `off` in its status,
/// stdout and stderr; empty where it does not.
pub fn differences(jobs: &Output, off: &Output) -> Vec<String> {
    let mut out = Vec::new();
    if jobs.status != off.status {
        out.push(format!("it ends with {:?}, and with the cache off with {:?}", jobs.status, off.status));
    }
    if jobs.stdout != off.stdout {
        out.push(format!("stdout\n--- jobs\n{}--- off\n{}", text(&jobs.stdout), text(&off.stdout)));
    }
    if printed(jobs) != printed(off) {
        out.push(format!("stderr\n--- jobs\n{}\n--- off\n{}", printed(jobs), printed(off)));
    }
    out
}

/// The programs the check cache takes, and from the logs' `check jobs: `
/// lines, the runs that a part's checks with jobs merged and the runs they
/// checked again by reason: the measure of how often the merge's rules
/// recheck.
#[derive(Default)]
pub struct Counts {
    pub taken: std::sync::atomic::AtomicUsize,
    pub checks: std::sync::atomic::AtomicUsize,
    pub merged: std::sync::atomic::AtomicUsize,
    pub rechecked: std::sync::Mutex<std::collections::BTreeMap<String, usize>>,
}

impl Counts {
    /// Adds a log's `check jobs: ` line: `... M merged, R checked again`,
    /// then `: <count> <reason>, ...` where R is above 0.
    pub fn add(&self, line: &str) {
        let Some((before, after)) = line.split_once(" merged, ") else { return };
        self.checks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let merged = merged_in(before);
        self.merged.fetch_add(merged, std::sync::atomic::Ordering::Relaxed);
        let Some((_, reasons)) = after.split_once(" checked again: ") else { return };
        let mut rechecked = self.rechecked.lock().unwrap();
        for part in reasons.split(", ") {
            if let Some((count, reason)) = part.split_once(' ') {
                *rechecked.entry(reason.to_string()).or_insert(0) += count.parse::<usize>().unwrap_or(0);
            }
        }
    }

    pub fn merged(&self) -> usize {
        self.merged.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn shown(&self) -> String {
        let rechecked = self.rechecked.lock().unwrap();
        let reasons: Vec<String> =
            rechecked.iter().map(|(reason, count)| format!("{count} {reason}")).collect();
        let total: usize = rechecked.values().sum();
        let checks = self.checks.load(std::sync::atomic::Ordering::Relaxed);
        let why = if reasons.is_empty() { String::new() } else { format!(": {}", reasons.join(", ")) };
        let taken = self.taken.load(std::sync::atomic::Ordering::Relaxed);
        let counts: Vec<&str> = job_counts().iter().copied().filter(|&jobs| jobs != "1").collect();
        format!(
            "{taken} taken by the check cache; at {} jobs, {checks} checks ran jobs, {} merged, {total} checked again{why}",
            counts.join(", "),
            self.merged()
        )
    }
}

/// `candidate` checked in `tree` at each of `job_counts()` under verify and
/// with the cache off, with caches under `cache`: each difference, named. The
/// check at 16 jobs goes first, and where its log has no `check D` line,
/// the check cache does not take the program (it links no module, or stops
/// before the loop), so `LSC_CHECK_JOBS` is never read and the program is
/// not checked again. The checks with jobs log, and `counts` adds their
/// `check jobs: ` lines.
pub fn check_failures(
    tree: &Path,
    candidate: &Candidate,
    cache: &Path,
    limit: Duration,
    counts: &Counts,
    mode: &str,
) -> Vec<String> {
    let args = ["check", candidate.flag, candidate.path.as_str()];
    let first = lsc_in_mode(tree, &args, &cache.join("16"), "16", true, limit, mode);
    if !text(&first.stderr).lines().any(|line| line.contains(": check D ")) {
        return Vec::new();
    }
    counts.taken.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let off = lsc_in(tree, &args, &cache.join("off"), "off", false, limit);
    let mut checks = vec![("16", first)];
    for &jobs in job_counts().iter().filter(|&&jobs| jobs != "16") {
        let log = jobs != "1";
        checks.push((jobs, lsc_in_mode(tree, &args, &cache.join(jobs), jobs, log, limit, mode)));
    }
    let shown = format!("{} {}", candidate.flag, candidate.path);
    let mut failures = Vec::new();
    for (jobs, checked) in &checks {
        for difference in differences(checked, &off) {
            failures.push(format!("{shown} at {jobs} jobs: {difference}"));
        }
        if *jobs != "1" {
            counts.add(&jobs_line(checked));
        }
    }
    failures
}

/// The runs a `check jobs: ` line's text before ` merged, ` says merged:
/// its last word.
pub fn merged_in(before: &str) -> usize {
    before.rsplit(' ').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0)
}

/// The `check jobs: ` line of a log, or "".
pub fn jobs_line(output: &Output) -> String {
    let err = text(&output.stderr);
    let line = err.lines().find(|line| line.contains(": check jobs: "));
    line.unwrap_or("").to_string()
}
