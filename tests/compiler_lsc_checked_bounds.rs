//! lsc's checked bounds in every CI run (the memory-safety hardening
//! decision): the programs CI already holds lsc to, built again with
//! `--checked-bounds` (compiler/lsc/checked_bounds.lsc). That build checks
//! at run time each index, `+`, `-`, `*`, `/` and `%` the checker proved,
//! from what the program holds and not from the checker's facts, and a
//! check that fails stops the run with SIGKILL and one line, `lsc: checked
//! bounds: <file:line:col>: <check>: ...`. Any such stop is a compiler
//! (prover) bug: on main there are none, and this test fails each one.
//!
//! 1. Each of `SCHEDULED` (tests/support/scheduled.rs), built with `lsc
//!    --scheduled --checked-bounds`, runs as its plain `lsc --scheduled`
//!    build does: the same stdout, stderr and exit status.
//! 2. Each program in tests/programs that lsc builds, built with
//!    `--checked-bounds` and its `// build:` flags, runs as its plain lsc
//!    build does. A program lsc refuses, saying why, is left out; one it
//!    builds plain but not checked fails, and so does a plain build that
//!    fails by a signal or says nothing, or a shard with no program lsc
//!    builds.
//! 3. The compiler itself: stage 1 (tests/support/lsc.rs) builds
//!    compiler/lsc with `--checked-bounds`, and that checked lsc builds
//!    compiler/lsc again, with no stop, to the bytes of stage 1's plain
//!    build of it (lsc's fixed point, tests/compiler_lsc_n12.rs). The
//!    checked lsc is not the plain one's bytes and holds a check's line
//!    with its site (`holds_site_line`); the plain one holds none. Each
//!    shard of parts 1 and 2 holds such a line too, in one of its checked
//!    builds at least.
//! 4. A planted prover bug (`--plant-prover-bug`, a dev build's only: the
//!    checker takes each index, `+`, `-`, `*`, `/` and `%` it cannot prove
//!    as proven) in programs the checker refuses,
//!    tests/compiler_lsc_checked_bounds/, one for each kind of site
//!    (`PLANTED`): built with `--checked-bounds` each stops by SIGKILL with
//!    its site and check (an index past the end of a list read, written or
//!    written with a struct in place, or of a `Bytes`; a `+`, `-` or `*`
//!    that overflows, an `int32`'s too; a divisor of 0, a `uint64`'s too;
//!    the least `int` over -1; a `+` and an index in a function whose only
//!    call is its check's stop), and built without it each holds no check's
//!    line, as a release build is proof-only. A freed buffer and an element
//!    past the buffer's capacity are checked but not tested: no planted
//!    proof reaches them.
//! 5. `lsc build`, `lsc run` and `lsc test` each pass `--checked-bounds`
//!    on, and keep a checked build apart from a plain one in their caches
//!    (selfcheck.lsc, which reads its own executable); `--target js`,
//!    wasm32 and node refuse it.
//! 6. The default (Q1 Option 1, item 4; checked_bounds.lsc,
//!    `boundsWanted`): with proven.lsc, a program the checker proves,
//!    `lsc build --dev`, `lsc build` of a test file and `lsc test` hold the
//!    checks with no flag; a plain `lsc build` holds none, under the very
//!    key and bytes of a `--no-checked-bounds` build, so a release build's
//!    key is the one it had; `--no-checked-bounds` leaves them out of each
//!    default; a node build takes the default silently; and
//!    `--checked-bounds` with `--no-checked-bounds` is refused.
//! 7. A check costs its compare and a jump, no more: a recursive
//!    function with a checked `-`, `+`, `*` or index, built with the flag
//!    (a release build, `--no-traps`), keeps its plain build's frame, and
//!    a checked op is computed once, with a `jo` right after it to the
//!    out-of-line stop (`FRAMES`, read with llvm-objdump).
//! 8. The arm64 lowering of the checks, the same checks through the arm64
//!    backend (`ARM64_LINUX`), run where this host runs arm64 Linux code
//!    (`arm64_runner`): natively, through qemu-user's binfmt_misc entry,
//!    or through `qemu-aarch64` on PATH, as our CI's hosts carry it with
//!    `LSC_QEMU_AARCH64_RUNS` set (tests/runtime_byte_scan_arm64.rs). Each
//!    planted program of part 4 stops there by SIGKILL with its site and
//!    check, and holds no check without the flag; every `ARM64_SAMPLE`th
//!    program of tests/programs runs checked as its plain arm64 build does,
//!    as in part 2; `lsc build` passes the flag on to an arm64 build; and
//!    an arm64 `lsc build --dev` of part 6's program holds the checks by
//!    default, and runs as its plain build does.
//!    For arm64 macOS, which shares that lowering, each planted program and
//!    selfcheck.lsc are cross-built and must hold a check's line with the
//!    flag and none without it. Where nothing here runs arm64 code the
//!    runs are skipped with a line saying so, unless `LSC_ARM64_RUNS` or
//!    `LSC_QEMU_AARCH64_RUNS` says the host runs it, which makes that a
//!    failure.
//!
//! A failure names the program, the build's words and both runs, and says
//! first when a check stopped it. A program on `ALLOWED` for a part
//! differs there for a bug filed as its issue: a run that ended and only
//! printed or exited otherwise is printed, not failed; a stop by a check,
//! a signal, a run past its limit or a refused build still fails, and so
//! does a listed program that runs as its plain build does, until its line
//! goes. `a_planted_stop_fails_the_shard` checks that a real stop fails.
//! Each of parts 1, 2 and 8 is split into shards (`SCHEDULED_SHARDS`,
//! `PROGRAMS_SHARDS`, `ARM64_SHARDS`), which nextest and our CI's slices
//! run at once.
//! Builds and runs go through tests/cpu_limit/, so a child killed by a
//! fault signal fails with its crash marker, and lsc is the shared build
//! (tests/support/lsc.rs).

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc.rs"]
mod shared_lsc;

#[path = "support/scheduled.rs"]
mod scheduled;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use scheduled::SCHEDULED;
use shared_lsc::{cpu_limit, lsc};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// The CPU time one build or one run of parts 1, 2 and 4 may take, as
/// tests/compiler_lsc_checked_runs.rs gives its own. A run stopped at its
/// limit is a failure that says so, not a hung test.
const LIMIT: Duration = Duration::from_secs(60);

/// The CPU time one build of compiler/lsc in part 3 may take: on Oct 13 on
/// a build host, at load 35, stage 1 built stage 2 in 55 s and stage 2
/// built stage 3 in 64 s (tests/compiler_lsc_n12.rs, `STAGE_LIMIT`, which
/// gives 600 s for the load of busy hosts); a checked lsc does more work.
const STAGE_LIMIT: Duration = Duration::from_secs(900);

/// The CPU time one `lsc build`, `lsc run` or `lsc test` of selfcheck.lsc
/// may take, its children's included, in a cache home of its own that the
/// first one fills.
const COMMAND_LIMIT: Duration = Duration::from_secs(600);

/// The start of a failed check's line, the one line it writes on stderr
/// before it stops the program with SIGKILL (checked_bounds.lsc,
/// `boundsLine` and `boundsStop`, and lower_list_methods.lsc,
/// `stopWithMessage`).
const REPORT: &str = "lsc: checked bounds: ";

/// The flag under test.
const FLAG: &str = "--checked-bounds";

/// The parts with many programs, for `ALLOWED`: a program in
/// tests/programs that `SCHEDULED` names too runs in parts 1 and 2, and
/// one in part 8's sample in parts 2 and 8.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Scheduled,
    Programs,
    /// Part 8's sample of tests/programs, built for `ARM64_LINUX`.
    Arm64Programs,
}

/// The programs, by path in the repository, sorted, and part, that run
/// otherwise under `--checked-bounds` today for a bug filed as the issue
/// beside each. A difference in what they print or the status they exit
/// with is printed, not failed (`Found::excusable`); a stop by a check
/// never is, since each is a prover bug to fix. A new one goes here only
/// with its issue, never silently.
const ALLOWED: &[(&str, Part, u32)] = &[];

/// How many tests share part 1, so that nextest runs them at once and no
/// one of them is a run's long pole: two builds and two runs of each
/// scheduled program. On a PR build host on Dec 8 2026 (32 cores at a
/// load of 30 to 40), 8 shards took 4 to 8 s each, 47 s in all.
const SCHEDULED_SHARDS: usize = 4;

/// How many tests share part 2: two builds and two runs of each program.
/// On that host then, 48 shards took 12 to 17 s each once lsc was built,
/// about 650 s in all; 24 shards of about 25 programs keep each well under
/// the minute that tests/compiler_lsc_checked_runs.rs budgets a shard.
const PROGRAMS_SHARDS: usize = 24;

/// The arm64 Linux target, whose lowering of the checks part 8 runs.
const ARM64_LINUX: &str = "arm64-linux";

/// The arm64 macOS target, which part 8 cross-builds but does not run.
const ARM64_MACOS: &str = "arm64-macos";

/// The CPU time one arm64 run of part 8 may take: under qemu-user a run
/// takes several times a native one's (tests/compiler_lsc_compare.rs,
/// `ARM64_RUN_LIMIT`, gives 60 s to runs with no checks).
const ARM64_LIMIT: Duration = Duration::from_secs(120);

/// Part 8 takes every `ARM64_SAMPLE`th program of tests/programs from the
/// first, sorted, as a sample: under qemu-user each run takes several
/// times its native time, and part 2 runs them all on x86_64.
const ARM64_SAMPLE: usize = 4;

/// How many tests share part 8's sample of tests/programs: two builds and
/// two runs of each program, the runs under qemu-user on our CI's hosts.
/// On a PR build host on Dec 8 2026 (16 cores), 4 shards of about 37
/// programs took 111 to 136 s each, through binfmt_misc and through
/// `qemu-aarch64` alike; 8 keep each near the minute that
/// tests/compiler_lsc_checked_runs.rs budgets a shard.
const ARM64_SHARDS: usize = 8;

/// The planted programs of part 4, in tests/compiler_lsc_checked_bounds/,
/// each with the site after its file name and the check its checked run's
/// line names: an index's `[`, 1-based, and an operator's column, the
/// place lsc's own refusal of it names too, but for `/` and `%`, whose
/// refusal names the divisor. One for each kind of site the build checks:
/// a `List` index read, written (`listAssign`) and written with a struct
/// in place (`assignStructInPlace`); a `Bytes` index; `+`, `-` and `*` of
/// an `int`, and `+` of an `int32`; `/` and `%` by 0, a `uint64` `/` by 0,
/// and the least `int` over -1; and a `+` and an index each in a function
/// whose only call is its check's stop, whose `Lowering.kept` therefore
/// stays 0 (checked_bounds.lsc, `boundsStop`). The checks that the
/// buffer is live and that the element ends within its capacity are not
/// tested here: no planted proof reaches them, since an index below a live
/// list's length is within its capacity.
const PLANTED: &[(&str, &str)] = &[
    ("tests/compiler_lsc_checked_bounds/index.lsc", ":8:9: index out of bounds: "),
    ("tests/compiler_lsc_checked_bounds/assign.lsc", ":8:9: index out of bounds: "),
    ("tests/compiler_lsc_checked_bounds/struct.lsc", ":13:9: index out of bounds: "),
    ("tests/compiler_lsc_checked_bounds/bytes.lsc", ":8:12: index out of bounds: "),
    ("tests/compiler_lsc_checked_bounds/overflow.lsc", ":7:11: overflow in `+`: "),
    ("tests/compiler_lsc_checked_bounds/subtract.lsc", ":8:13: overflow in `-`: "),
    ("tests/compiler_lsc_checked_bounds/multiply.lsc", ":7:11: overflow in `*`: "),
    ("tests/compiler_lsc_checked_bounds/narrow.lsc", ":9:18: overflow in `+`: "),
    ("tests/compiler_lsc_checked_bounds/divide.lsc", ":7:11: divide by zero: "),
    ("tests/compiler_lsc_checked_bounds/remainder.lsc", ":7:11: divide by zero: "),
    ("tests/compiler_lsc_checked_bounds/unsigned.lsc", ":9:9: divide by zero: "),
    ("tests/compiler_lsc_checked_bounds/least.lsc", ":9:9: overflow in `/`: "),
    ("tests/compiler_lsc_checked_bounds/leaf_sum.lsc", ":8:5: overflow in `+`: "),
    ("tests/compiler_lsc_checked_bounds/leaf_index.lsc", ":8:5: index out of bounds: "),
];

/// The program that says whether it was built with `--checked-bounds`,
/// for `each_command_passes_the_flag_on_and_keeps_its_builds_apart`.
const SELFCHECK: &str = "tests/compiler_lsc_checked_bounds/selfcheck.lsc";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory =
        target_tmpdir().join("compiler-lsc-checked-bounds").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The `.lsc` files of tests/programs, relative to the repository, sorted.
fn programs() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(root().join("tests/programs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "lsc"))
        .map(|path| format!("tests/programs/{}", path.file_name().unwrap().to_str().unwrap()))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in tests/programs");
    files
}

/// The flags of the `// build:` lines of `path`, relative to the
/// repository, which lsc takes before the path.
fn build_flags(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    text.lines()
        .filter_map(|line| comments::directive(line, " build:"))
        .flat_map(|flags| flags.split_whitespace().map(str::to_string))
        .collect()
}

/// Every `shards`th item of `items` from the `shard`th.
fn shard_of<T>(items: Vec<T>, shard: usize, shards: usize) -> Vec<T> {
    items.into_iter().skip(shard).step_by(shards).collect()
}

/// The file name of `path` without `.lsc`.
fn stem(path: &str) -> String {
    Path::new(path).file_stem().unwrap().to_string_lossy().into_owned()
}

/// lsc's dev build (`--dev`) of `source`, relative to the repository,
/// into `out`, with `words` before the source: its output, or why it was
/// stopped.
fn build(words: &[String], source: &str, out: &Path) -> Result<Output, String> {
    cpu_limit::run(
        Command::new(lsc())
            .current_dir(root())
            .stdin(Stdio::null())
            .arg("--dev")
            .args(words)
            .arg(source)
            .arg("-o")
            .arg(out),
        LIMIT,
    )
}

/// A run of `program` in the repository, with no arguments, no stdin and
/// in a process group of its own that ends with it: its output, or why it
/// was stopped.
fn run(program: &Path) -> Result<Output, String> {
    cpu_limit::run_group(Command::new(program).current_dir(root()).stdin(Stdio::null()), LIMIT)
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// One thing wrong with a program's checked build or run.
struct Found {
    /// Whether `ALLOWED` may excuse it: a checked run that ended by itself,
    /// with no check's line and no signal, and differs from its plain
    /// build's run only in what it printed or the status it exited with.
    excusable: bool,
    /// What to say: the program, the build's words, and both runs.
    text: String,
}

impl Found {
    /// A failure that `ALLOWED` never excuses.
    fn fails(text: String) -> Found {
        Found { excusable: false, text }
    }
}

/// Where `checked`, the run of `source` built with `words`, differs from
/// `plain`, the run of its plain build, or writes a check's line, or None.
/// The line counts wherever it starts on stderr, as `stopWithMessage` may
/// write it after part of a line.
fn difference(
    source: &str,
    words: &[String],
    plain: &Output,
    checked: &Result<Output, String>,
) -> Option<Found> {
    let what = format!("{source} built with `{}`", words.join(" "));
    let checked = match checked {
        Ok(output) => output,
        Err(error) => return Some(Found::fails(format!("{what}: its run {error}"))),
    };
    let stderr = lossy(&checked.stderr);
    let report = stderr.find(REPORT).map(|at| stderr[at..].lines().next().unwrap_or(REPORT));
    let signal = checked.status.signal();
    let same =
        checked.stdout == plain.stdout && checked.stderr == plain.stderr && checked.status == plain.status;
    if same && report.is_none() {
        return None;
    }
    let head = match (report, signal) {
        (Some(line), _) => format!("{what}: a check stopped it, a compiler (prover) bug: {line}"),
        (None, Some(number)) => format!("{what}: its run ended by signal {number}"),
        (None, None) => format!("{what}: it runs otherwise than its plain build"),
    };
    let text = format!(
        "{head}\n--- plain lsc ({})\nstdout:\n{}stderr:\n{}--- checked ({})\nstdout:\n{}stderr:\n{}",
        plain.status,
        lossy(&plain.stdout),
        lossy(&plain.stderr),
        checked.status,
        lossy(&checked.stdout),
        stderr
    );
    Some(Found { excusable: report.is_none() && signal.is_none(), text })
}

/// The issue `ALLOWED` gives `source` in `part`, if it lists it there.
fn allowed(part: Part, source: &str) -> Option<u32> {
    ALLOWED.iter().find(|(path, at, _)| *path == source && *at == part).map(|(_, _, issue)| *issue)
}

/// Adds the failures of one program, `found`, to `failures`. Where
/// `ALLOWED` lists it, with `issue`, an excusable one is printed instead,
/// and no failure at all is one: the line to delete.
fn settle(issue: Option<u32>, source: &str, found: Vec<Found>, failures: &mut Vec<String>) {
    let Some(issue) = issue else {
        failures.extend(found.into_iter().map(|found| found.text));
        return;
    };
    if found.is_empty() {
        failures.push(format!(
            "{source} runs with `{FLAG}` as its plain build does: delete its line from ALLOWED (#{issue})"
        ));
    }
    for found in found {
        if found.excusable {
            eprintln!("allowed for #{issue}: {}", found.text);
        } else {
            failures.push(found.text);
        }
    }
}

/// `lsc --scheduled` for this machine, as tests/compiler_lsc_n9.rs builds
/// `SCHEDULED`: `--scheduled` first, then `source`'s `// build:` flags,
/// then the target, with `extra` after.
fn scheduled_words(source: &str, extra: &[String]) -> Vec<String> {
    let mut words = vec!["--scheduled".to_string()];
    words.extend(build_flags(source));
    words.extend(["--target", "x86_64-linux"].map(str::to_string));
    words.extend_from_slice(extra);
    words
}

/// The checked build of `source` with `words`, into `out`, run by `run`
/// against `plain`: what differs, or that lsc builds it plain (with
/// `plain_words`) but not checked; and whether the build holds a check's
/// line with its site (`holds_site_line`).
fn checked_against(
    source: &str,
    plain_words: &[String],
    words: &[String],
    plain: &Output,
    out: &Path,
    run: &dyn Fn(&Path) -> Result<Output, String>,
) -> (Vec<Found>, bool) {
    let mut sited = false;
    let found = match build(words, source, out) {
        Ok(output) if output.status.success() => {
            sited = std::fs::read(out).is_ok_and(|bytes| holds_site_line(&bytes));
            difference(source, words, plain, &run(out)).into_iter().collect()
        }
        Ok(output) => vec![Found::fails(format!(
            "{source}: lsc builds it with `{}` but not with `{}`: {}\n{}",
            plain_words.join(" "),
            words.join(" "),
            output.status,
            lossy(&output.stderr)
        ))],
        Err(error) => vec![Found::fails(format!("{source} built with `{}`: {error}", words.join(" ")))],
    };
    let _ = std::fs::remove_file(out);
    (found, sited)
}

/// The failure of a shard in which no checked build holds a check's line
/// with its site: the flag reached none of its builds.
fn unsited(what: String) -> String {
    format!("no build with `{FLAG}` of {what} holds a check's line with its site: the flag checked nothing")
}

/// Part 1, for every `SCHEDULED_SHARDS`th program of `SCHEDULED` from the
/// `shard`th: its plain scheduled build and its checked one, each run.
/// Each file name starts with the program's place in `SCHEDULED`, since
/// its folders share names.
fn scheduled_shard(shard: usize) {
    let directory = scratch(&format!("scheduled-{shard}"));
    let mut failures = Vec::new();
    let mut any_sited = false;
    for (index, source) in shard_of(SCHEDULED.iter().enumerate().collect(), shard, SCHEDULED_SHARDS) {
        let name = format!("{index}-{}", stem(source));
        let plain_words = scheduled_words(source, &[]);
        let plain_out = directory.join(format!("{name}.plain"));
        let plain = match build(&plain_words, source, &plain_out) {
            Ok(output) if output.status.success() => run(&plain_out),
            Ok(output) => Err(format!("does not build: {}\n{}", output.status, lossy(&output.stderr))),
            Err(error) => Err(error),
        };
        let _ = std::fs::remove_file(&plain_out);
        let plain = match plain {
            Ok(output) => output,
            Err(error) => {
                failures.push(format!("{source} built with `{}`: {error}", plain_words.join(" ")));
                continue;
            }
        };
        let words = scheduled_words(source, &[FLAG.to_string()]);
        let out = directory.join(format!("{name}.checked"));
        let (found, sited) = checked_against(source, &plain_words, &words, &plain, &out, &run);
        any_sited |= sited;
        settle(allowed(Part::Scheduled, source), source, found, &mut failures);
    }
    if !any_sited {
        failures.push(unsited(format!("scheduled shard {shard}")));
    }
    assert!(failures.is_empty(), "{} failures:\n\n{}", failures.len(), failures.join("\n\n"));
}

/// Part 2, for every `PROGRAMS_SHARDS`th program of tests/programs from
/// the `shard`th that lsc builds: its plain build and its build with
/// `--checked-bounds`, each with its `// build:` flags, the checked run
/// against the plain run. A plain build that lsc refuses, saying why on
/// stderr, is left out; one that fails by a signal or says nothing is a
/// failure, and so is a shard in which lsc builds none.
fn programs_shard(shard: usize) {
    let sources = shard_of(programs(), shard, PROGRAMS_SHARDS);
    programs_run_as_plain(&format!("programs shard {shard}"), sources, &[], Part::Programs, &run);
}

/// Part 2 for `sources`, `what` in a failure: each built with its
/// `// build:` flags and then `target` (lsc takes `--target` after a build
/// line's `--memory`), plain and with `--checked-bounds`, each run by
/// `run`, the checked run against the plain one, `ALLOWED` read for
/// `part`.
fn programs_run_as_plain(
    what: &str,
    sources: Vec<String>,
    target: &[&str],
    part: Part,
    run: &dyn Fn(&Path) -> Result<Output, String>,
) {
    let directory = scratch(&what.replace(' ', "-"));
    let mut failures = Vec::new();
    let mut built = 0;
    let mut any_sited = false;
    for source in sources {
        let name = stem(&source);
        let mut flags = build_flags(&source);
        flags.extend(target.iter().map(|word| word.to_string()));
        let plain_out = directory.join(format!("{name}.plain"));
        let plain = match build(&flags, &source, &plain_out) {
            Ok(output) if output.status.success() => run(&plain_out),
            // lsc refuses it, so no CI run holds lsc's build of it.
            Ok(output) if output.status.signal().is_none() && !output.stderr.trim_ascii().is_empty() => {
                let stderr = lossy(&output.stderr);
                eprintln!("{source}: lsc refuses it, so it is left out: {}", stderr.trim_end());
                continue;
            }
            Ok(output) => Err(format!("its build fails and says nothing: {}", output.status)),
            Err(error) => Err(error),
        };
        let _ = std::fs::remove_file(&plain_out);
        built += 1;
        let plain = match plain {
            Ok(output) => output,
            Err(error) => {
                failures.push(format!("{source}, plain lsc: {error}"));
                continue;
            }
        };
        let words: Vec<String> = std::iter::once(FLAG.to_string()).chain(flags.iter().cloned()).collect();
        let out = directory.join(format!("{name}.checked"));
        let (found, sited) = checked_against(&source, &flags, &words, &plain, &out, run);
        any_sited |= sited;
        settle(allowed(part, &source), &source, found, &mut failures);
    }
    if built == 0 {
        failures.push(format!("lsc refuses every program of {what}"));
    } else if !any_sited {
        failures.push(unsited(what.to_string()));
    }
    assert!(failures.is_empty(), "{} failures:\n\n{}", failures.len(), failures.join("\n\n"));
}

/// `compiler` builds compiler/lsc for this host to `out`, with `words`
/// first; `what` names the build in a failure, which names a check's stop
/// first.
fn build_lsc(compiler: &Path, words: &[&str], out: &Path, what: &str) {
    let mut command = Command::new(compiler);
    // A stack arena, as tests/compiler_lsc_n12.rs builds the stages: lsc
    // is a scheduled program.
    command
        .current_dir(root())
        .stdin(Stdio::null())
        .args(words)
        .args(["--stack", "1_gib", "--target", shared_lsc::HOST_TARGET, "compiler/lsc", "-o"])
        .arg(out);
    let output = cpu_limit::run(&mut command, STAGE_LIMIT).unwrap_or_else(|error| panic!("{what}: {error}"));
    let stderr = lossy(&output.stderr);
    if let Some(at) = stderr.find(REPORT) {
        panic!(
            "{what}: a check stopped it, a compiler (prover) bug: {}\nstderr:\n{stderr}",
            stderr[at..].lines().next().unwrap_or(REPORT)
        );
    }
    assert!(
        output.status.success(),
        "{what}: {}\nstdout:\n{}\nstderr:\n{stderr}",
        output.status,
        lossy(&output.stdout)
    );
}

/// Part 3: lsc built with `--checked-bounds` builds itself with no stop,
/// to the bytes of stage 1's plain build of it, which is lsc's fixed
/// point (tests/compiler_lsc_n12.rs holds stage 3 to stage 2).
#[test]
fn lsc_built_with_checked_bounds_builds_itself_to_the_same_bytes() {
    // In the home made for this checkout, so the stages read this
    // checkout's runtime wherever the target directory is
    // (tests/support/lsc.rs).
    let directory = shared_lsc::homed_scratch("compiler-lsc-checked-bounds-stages");
    let stage2 = directory.join("stage2");
    let checked = directory.join("stage2-checked");
    let again = directory.join("stage3-from-checked");
    build_lsc(lsc(), &[], &stage2, "stage 1's build of compiler/lsc");
    build_lsc(lsc(), &[FLAG], &checked, "stage 1's build of compiler/lsc with `--checked-bounds`");
    build_lsc(&checked, &[], &again, "the checked stage 2's build of compiler/lsc");
    let two = std::fs::read(&stage2).unwrap();
    let three = std::fs::read(&again).unwrap();
    let first = two.iter().zip(&three).position(|(a, b)| a != b).unwrap_or(two.len().min(three.len()));
    assert!(
        two == three,
        "the checked stage 2's build of compiler/lsc ({} bytes) is not stage 2 ({} bytes): the first byte that differs is at {first}",
        three.len(),
        two.len()
    );
    // lsc's own source holds `checked bounds: ` with no site
    // (checked_bounds.lsc, `boundsLine`), and docs/reference.md, which lsc
    // holds for `lsc doc`, holds a check's line with `<file>`: only a
    // check's line, with a real site, says the flag checked anything.
    let checked = std::fs::read(&checked).unwrap();
    assert!(checked != two, "stage 1's build of compiler/lsc with `{FLAG}` is its plain build's bytes");
    assert!(
        holds_site_line(&checked),
        "stage 1's build of compiler/lsc with `{FLAG}` holds no check's line with its site"
    );
    assert!(!holds_site_line(&two), "stage 1's plain build of compiler/lsc holds a check's line");
    // The stages take about 66 MB; a failed run keeps them to read.
    std::fs::remove_dir_all(&directory).ok();
}

/// The file name of `path`, as a check's line names its file (lsc's
/// places, as a trapped sum's line names them).
fn file_name(path: &str) -> String {
    Path::new(path).file_name().unwrap().to_string_lossy().into_owned()
}

/// Whether `bytes`, a build, hold a check's line with its site: `REPORT`,
/// then `<name>.lsc:<line>:<col>: `, as stopWithMessage keeps each line
/// whole among a checked build's data. A name is a run of bytes but space,
/// newline, NUL and `:` that ends `.lsc`, and line and column are digits.
fn holds_site_line(bytes: &[u8]) -> bool {
    let report = REPORT.as_bytes();
    let mut from = 0;
    while let Some(at) = bytes[from..].windows(report.len()).position(|window| window == report) {
        let start = from + at + report.len();
        if site_follows(&bytes[start..]) {
            return true;
        }
        from = from + at + 1;
    }
    false
}

/// Whether `rest` starts `<name>.lsc:<line>:<col>: ` (`holds_site_line`).
fn site_follows(rest: &[u8]) -> bool {
    let name = rest.iter().position(|byte| matches!(byte, b' ' | b'\n' | 0 | b':')).unwrap_or(rest.len());
    if name <= ".lsc".len() || !rest[..name].ends_with(b".lsc") {
        return false;
    }
    let mut at = name;
    for _ in 0..2 {
        if rest.get(at) != Some(&b':') {
            return false;
        }
        let digits = rest[at + 1..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        at += 1 + digits;
    }
    rest[at..].starts_with(b": ")
}

/// `holds_site_line` takes a check's line with a real site, and nothing
/// short of one: `REPORT` alone, or with `<file>`, as docs/reference.md
/// writes it.
#[test]
fn a_site_line_is_a_check_s_line_with_its_site() {
    let line = |rest: &str| format!("x\0{REPORT}{rest}").into_bytes();
    assert!(holds_site_line(&line("index.lsc:8:9: index out of bounds: ")));
    assert!(holds_site_line(&line("lib/a-b.test.lsc:120:31: overflow in `+`: ")));
    assert!(holds_site_line(&[line("").as_slice(), &line("a.lsc:1:2: d")].concat()));
    for rest in [
        "",
        "<file>:<line>:<col>: ",
        "a.lsc:1: x",
        "a.lsc:1:2 x",
        "a.ls:1:2: x",
        ".lsc:1:2: x",
        "a b.lsc:1:2: x",
    ] {
        assert!(!holds_site_line(&line(rest)), "{rest:?}");
    }
}

/// Part 4: each of `PLANTED`, a program the checker refuses, built with
/// the planted prover bug and `--checked-bounds`, stops with SIGKILL and
/// its line, which names its site and check; built with the plant alone,
/// it holds no check (a release build is proof-only); and without the
/// plant lsc refuses it, so the plant is what let it through.
#[test]
fn a_planted_prover_bug_stops_at_each_check() {
    let directory = scratch("planted");
    let plant = "--plant-prover-bug".to_string();
    for (source, site) in PLANTED {
        let name = stem(source);
        let refused = build(&[], source, &directory.join(format!("{name}.plain"))).unwrap();
        assert!(
            !refused.status.success() && lossy(&refused.stderr).contains("cannot prove"),
            "{source}: lsc does not refuse it as unproven: {}\n{}",
            refused.status,
            lossy(&refused.stderr)
        );
        let words = [plant.clone(), FLAG.to_string()];
        let out = directory.join(format!("{name}.checked"));
        let built = build(&words, source, &out).unwrap();
        assert!(
            built.status.success(),
            "{source}, `{}`: {}\n{}",
            words.join(" "),
            built.status,
            lossy(&built.stderr)
        );
        let ran = run(&out).unwrap();
        let stderr = lossy(&ran.stderr);
        let line = format!("{REPORT}{}{site}", file_name(source));
        assert_eq!(
            ran.status.signal(),
            Some(9),
            "{source}, `{}`: not stopped by SIGKILL\n{stderr}",
            words.join(" ")
        );
        assert!(
            stderr.lines().any(|text| text.starts_with(&line) && text.contains("compiler (prover) bug")),
            "{source}, `{}`: no line that starts `{line}`:\n{stderr}",
            words.join(" ")
        );
        let words = [plant.clone()];
        let out = directory.join(format!("{name}.planted"));
        let built = build(&words, source, &out).unwrap();
        assert!(
            built.status.success(),
            "{source}, `{}`: {}\n{}",
            words.join(" "),
            built.status,
            lossy(&built.stderr)
        );
        assert!(
            !holds_site_line(&std::fs::read(&out).unwrap()),
            "{source}, built without `{FLAG}`, holds a check's line"
        );
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// `--plant-prover-bug` is a dev build's only, `--checked-bounds` comes
/// once at most, and a build for a target with no checks refuses it.
#[test]
fn the_flags_refuse_what_they_cannot_do() {
    let directory = scratch("refusals");
    let source = "tests/compiler_lsc_checked_bounds/divide.lsc";
    let out = directory.join("out");
    let refusal = |command: &mut Command| {
        let output = cpu_limit::run(command.current_dir(root()).stdin(Stdio::null()), LIMIT).unwrap();
        assert!(!output.status.success(), "{command:?} builds");
        assert!(!out.exists(), "{command:?} writes its out");
        lossy(&output.stderr)
    };
    let stderr = refusal(Command::new(lsc()).args(["--plant-prover-bug", FLAG, source, "-o"]).arg(&out));
    assert!(stderr.contains("`--plant-prover-bug` is a dev build's: add `--dev`"), "{stderr}");
    let stderr = refusal(Command::new(lsc()).args(["--dev", FLAG, FLAG, source, "-o"]).arg(&out));
    assert!(stderr.contains("`--checked-bounds` is given twice"), "{stderr}");
    let elsewhere =
        |target: &str| format!("`--checked-bounds` checks a native build: `--target {target}` has no checks");
    for target in ["wasm32", "node", "js"] {
        let stderr =
            refusal(Command::new(lsc()).args(["build", FLAG, "--target", target, source, "-o"]).arg(&out));
        assert!(stderr.contains(&elsewhere(target)), "{target}: {stderr}");
    }
    let stderr = refusal(Command::new(lsc()).args(["run", "--target", "node", FLAG, source]));
    assert!(stderr.contains(&elsewhere("node")), "lsc run: {stderr}");
    let stderr = refusal(Command::new(lsc()).args([
        "test",
        "--target",
        "node",
        FLAG,
        "tests/compiler_lsc_checked_bounds",
    ]));
    assert!(stderr.contains(&elsewhere("node")), "lsc test: {stderr}");
    std::fs::remove_dir_all(&directory).ok();
}

/// `command` in `dir`, with `home` as its cache home and none of the
/// cache's or `lsc test`'s settings a developer's shell or a CI part may
/// set (as tests/compiler_lsc_test.rs, `environment`, keeps them out).
fn in_home(command: &mut Command, dir: &Path, home: &Path) -> Output {
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("XDG_CACHE_HOME", home)
        .env("LSC_NODE_GAPS", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off");
    for name in [
        "LSC_CLANG_JOBS",
        "LSC_CLANG_WAIT_SECS",
        "LSC_UNIT_CACHE",
        "LSC_RUN_CACHE",
        "LSC_RUN_CACHE_LOG",
        "LSC_RUN_CACHE_MAX_BYTES",
        "LSC_RUN_SCRIPT",
        "LSC_REACHED_ONLY",
        "LSC_TEST_FACTS",
        "LSC_TEST_FACTS_READ",
        "LSC_TEST_CONTAIN",
        "LSC_TEST_FILES",
        "LSC_TEST_TMPDIR",
    ] {
        command.env_remove(name);
    }
    cpu_limit::run(command, COMMAND_LIMIT).unwrap_or_else(|error| panic!("{command:?}: {error}"))
}

/// What selfcheck.lsc said of its build in `output`, its own or that of
/// the lsc that ran it: `checked` or `plain`, once.
fn said(what: &str, output: &Output) -> &'static str {
    let text = format!("{}{}", lossy(&output.stdout), lossy(&output.stderr));
    let checked = text.contains("selfcheck: checked");
    let plain = text.contains("selfcheck: plain");
    assert!(
        output.status.success() && checked != plain,
        "{what}: {}, not one word of selfcheck.lsc's:\n{text}",
        output.status
    );
    if checked { "checked" } else { "plain" }
}

/// `lsc build`, `lsc run` and `lsc test` each pass `--checked-bounds` on
/// to the build of selfcheck.lsc, which reads its own executable, and
/// each keeps the checked build apart from the plain one in its caches:
/// plain, then checked, then plain again, in one cache home, and only the
/// checked one holds checks. `lsc test` checks by default (part 6), so its
/// plain rounds pass `--no-checked-bounds`, and with neither flag it is
/// checked, from the same cache home.
#[test]
fn each_command_passes_the_flag_on_and_keeps_its_builds_apart() {
    let directory = scratch("commands");
    let home = directory.join("cache");
    let tree = directory.join("tests");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::copy(root().join(SELFCHECK), tree.join("test_selfcheck.lsc")).unwrap();
    let out = directory.join("selfcheck");
    for (round, flags) in [&[][..], &[FLAG][..], &[][..]].into_iter().enumerate() {
        let want = if flags.is_empty() { "plain" } else { "checked" };
        let words = |command: &str| [&[command][..], flags].concat().join(" ");
        let built = in_home(
            Command::new(lsc()).arg("build").args(flags).arg(SELFCHECK).arg("-o").arg(&out),
            &root(),
            &home,
        );
        assert!(built.status.success(), "lsc {}: {}\n{}", words("build"), built.status, lossy(&built.stderr));
        let ran = run(&out).unwrap();
        assert_eq!(said(&format!("round {round}, lsc {}", words("build")), &ran), want);
        let ran = in_home(Command::new(lsc()).arg("run").args(flags).arg(SELFCHECK), &root(), &home);
        assert_eq!(said(&format!("round {round}, lsc {}", words("run")), &ran), want);
        let test_flags = if flags.is_empty() { &[NO_FLAG][..] } else { flags };
        let tested = in_home(Command::new(lsc()).args(["test", "--verbose"]).args(test_flags), &tree, &home);
        let what = format!("round {round}, lsc test --verbose {}", test_flags.join(" "));
        assert_eq!(said(&what, &tested), want);
    }
    let tested = in_home(Command::new(lsc()).args(["test", "--verbose"]), &tree, &home);
    assert_eq!(said("lsc test --verbose, by default", &tested), "checked");
    std::fs::remove_dir_all(&directory).ok();
}

/// Part 6's program, which the checker proves: it builds without the
/// plant, its run prints 10, and a build with checked bounds holds its
/// index's check.
const PROVEN: &str = "tests/compiler_lsc_checked_bounds/proven.lsc";

/// The off switch of part 6.
const NO_FLAG: &str = "--no-checked-bounds";

/// The refusal of both flags (checked_bounds.lsc, `checkedBoundsBoth`).
const BOTH: &str = "`--checked-bounds` checks each proof at run time and `--no-checked-bounds` leaves the checks out: give one";

/// Whether a file under `directory`, at any depth, holds a check's line
/// with its site (`holds_site_line`).
fn any_file_holds_site_line(directory: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return false;
    };
    entries.flatten().any(|entry| match entry.file_type() {
        Ok(kind) if kind.is_dir() => any_file_holds_site_line(&entry.path()),
        Ok(kind) if kind.is_file() => std::fs::read(entry.path()).is_ok_and(|bytes| holds_site_line(&bytes)),
        _ => false,
    })
}

/// `compiler` with `words`, in `dir`, with `cache` as its cache home, the
/// cache log on and none of the settings a developer's shell or a CI part
/// may give lsc (tests/compiler_lsc_test.rs, `environment`).
fn cached(compiler: &Path, dir: &Path, words: &[&str], cache: &Path) -> Output {
    let mut command = Command::new(compiler);
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .args(words)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_NODE_GAPS", "off")
        .env("LSC_OUTPUT_LINK", "off");
    for name in [
        "LSC_CLANG_JOBS",
        "LSC_CLANG_WAIT_SECS",
        "LSC_UNIT_CACHE",
        "LSC_RUN_CACHE",
        "LSC_RUN_CACHE_MAX_BYTES",
        "LSC_RUN_SCRIPT",
        "LSC_REACHED_ONLY",
        "LSC_TEST_FACTS",
        "LSC_TEST_FACTS_READ",
        "LSC_TEST_CONTAIN",
        "LSC_TEST_FILES",
        "LSC_TEST_TMPDIR",
        "LSC_JOBS",
        "LSC_RESERVED_JOBS",
        "PICK_JOBS",
    ] {
        command.env_remove(name);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("lsc {}: {error}", words.join(" ")))
}

/// Part 6: checked bounds are on by default in a dev build, a test file's
/// build and `lsc test` (on x86_64 Linux, where this file runs; part 8
/// checks arm64's default), off
/// in a plain build, whose key and bytes are a
/// `--no-checked-bounds` build's, and off with `--no-checked-bounds`
/// wherever they are on by default.
#[test]
fn checks_are_on_by_default_in_dev_and_test_builds() {
    // In the home made for this checkout, so lsc reads this checkout's
    // runtime; with a copy of lsc of this test's own, as the run cache
    // keys lsc by its identity and other tests touch the shared one
    // (tests/compiler_lsc_test.rs, `own_lsc`).
    let directory = shared_lsc::homed_scratch("compiler-lsc-checked-bounds-default");
    let compiler = directory.join("lsc-copy");
    std::fs::copy(lsc(), &compiler).unwrap();
    let tree = directory.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let test_file = tree.join("test_proven.lsc");
    std::fs::copy(root().join(PROVEN), &test_file).unwrap();
    let test_file = test_file.to_str().unwrap().to_string();

    // Each build with `words` of `source` into `name`, with `cache` as its
    // cache home: its program and what lsc said.
    let build = |name: &str, words: &[&str], source: &str, cache: &str| -> (PathBuf, String) {
        let out = directory.join(name);
        let out_text = out.to_str().unwrap().to_string();
        let mut all = vec!["build"];
        all.extend_from_slice(words);
        all.extend_from_slice(&[source, "-o", &out_text]);
        let built = cached(&compiler, &root(), &all, &directory.join(cache));
        let said = lossy(&built.stderr);
        assert!(built.status.success(), "lsc {}: {}\n{said}", all.join(" "), built.status);
        (out, said)
    };

    for (name, words, source, on) in [
        ("plain", &[][..], PROVEN, false),
        ("dev", &["--dev"][..], PROVEN, true),
        ("dev-off", &["--dev", NO_FLAG][..], PROVEN, false),
        ("given", &[FLAG][..], PROVEN, true),
        ("test-file", &[][..], test_file.as_str(), true),
        ("test-file-off", &[NO_FLAG][..], test_file.as_str(), false),
    ] {
        let (out, _) = build(name, words, source, &format!("cache-{name}"));
        let program = std::fs::read(&out).unwrap();
        assert_eq!(
            holds_site_line(&program),
            on,
            "`lsc build {} {source}`: {}",
            words.join(" "),
            if on { "holds no check, where checks are on by default" } else { "holds a check" }
        );
        let ran = run(&out).unwrap();
        assert!(
            ran.status.success() && ran.stdout == b"10\n",
            "`lsc build {} {source}`'s run: {}\nstdout:\n{}stderr:\n{}",
            words.join(" "),
            ran.status,
            lossy(&ran.stdout),
            lossy(&ran.stderr)
        );
    }

    // A plain build's key is a `--no-checked-bounds` build's, which takes
    // its program from the cache, the same bytes: the key holds the checks
    // only where they are on (build_cache.lsc, `keyBytes`), so a release
    // build keeps the key it had before the default.
    let (plain, said) = build("key-plain", &[], PROVEN, "cache-key");
    assert!(said.contains("lsc build: cache miss"), "{said}");
    let (off, said) = build("key-off", &[NO_FLAG], PROVEN, "cache-key");
    assert!(said.contains("lsc build: cache hit"), "a `{NO_FLAG}` build is not a plain build's key: {said}");
    assert!(std::fs::read(&plain).unwrap() == std::fs::read(&off).unwrap());
    // A dev build's default is a key of its own, which the off switch's
    // build does not share.
    let (_, said) = build("key-dev", &["--dev"], PROVEN, "cache-key");
    assert!(said.contains("lsc build: cache miss"), "{said}");
    let (_, said) = build("key-dev-off", &["--dev", NO_FLAG], PROVEN, "cache-key");
    assert!(said.contains("lsc build: cache miss"), "{said}");

    // A node build has no checks: the default leaves it as it was, and
    // says nothing of them.
    let (_, said) = build("node.mjs", &["--dev", "--target", "node"], PROVEN, "cache-node");
    assert!(!said.contains("checked-bounds"), "{said}");

    // `lsc test` builds its tests with the checks by default, into the run
    // cache, and without them with `--no-checked-bounds`.
    for (words, on) in [(&["--jobs", "1"][..], true), (&["--jobs", "1", NO_FLAG][..], false)] {
        let cache = directory.join(if on { "cache-test" } else { "cache-test-off" });
        let tested = cached(&compiler, &tree, &[&["test"][..], words].concat(), &cache);
        assert!(
            tested.status.success(),
            "lsc test {}: {}\nstdout:\n{}stderr:\n{}",
            words.join(" "),
            tested.status,
            lossy(&tested.stdout),
            lossy(&tested.stderr)
        );
        assert_eq!(
            any_file_holds_site_line(&cache),
            on,
            "`lsc test {}`: {}",
            words.join(" "),
            if on { "its build holds no check" } else { "its build holds a check" }
        );
    }

    // Both flags at once are refused, by each command.
    let refusals: [&[&str]; 4] = [
        &["build", FLAG, NO_FLAG, PROVEN, "-o", "/nonexistent/out"],
        &["run", FLAG, NO_FLAG, PROVEN],
        &["run", "--dev", NO_FLAG, NO_FLAG, PROVEN],
        &["test", FLAG, NO_FLAG, "--jobs", "1"],
    ];
    for words in refusals {
        let dir = if words[0] == "test" { tree.clone() } else { root() };
        let refused = cached(&compiler, &dir, words, &directory.join("cache-refused"));
        let said = lossy(&refused.stderr);
        assert!(!refused.status.success(), "lsc {} is not refused: {said}", words.join(" "));
        let why =
            if words.contains(&FLAG) { BOTH.to_string() } else { format!("`{NO_FLAG}` is given twice") };
        assert!(said.contains(&why), "lsc {}: not `{why}`:\n{said}", words.join(" "));
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// How this host runs an arm64 Linux build: as it is, where the kernel
/// takes it (an arm64 host, or qemu-user's binfmt_misc entry, as on a
/// build host), or through qemu-user on PATH (our CI's hosts, which have
/// no binfmt_misc entry).
#[derive(Clone, Copy, Debug)]
enum Arm64Runner {
    Directly,
    Through(&'static str),
}

/// The environment variables that say this host runs arm64 Linux code, so
/// that a host where nothing runs it fails part 8 rather than skip it:
/// `LSC_ARM64_RUNS`, as the other arm64 tests read it, and
/// `LSC_QEMU_AARCH64_RUNS`, which our CI's hosts set with `qemu-aarch64`
/// on PATH (tests/runtime_byte_scan_arm64.rs).
fn arm64_promised() -> Option<&'static str> {
    ["LSC_ARM64_RUNS", "LSC_QEMU_AARCH64_RUNS"].into_iter().find(|name| std::env::var_os(name).is_some())
}

/// How this host runs an arm64 Linux build, asked once with selfcheck.lsc
/// built for `ARM64_LINUX`; null where nothing here runs one (the kernel
/// refuses it, ENOEXEC, and no qemu-user is on PATH). With
/// `LSC_QEMU_AARCH64_RUNS` set, only qemu-user on PATH counts, as
/// tests/runtime_byte_scan_arm64.rs reads it.
fn arm64_runner() -> Option<Arm64Runner> {
    static RUNNER: std::sync::OnceLock<Option<Arm64Runner>> = std::sync::OnceLock::new();
    *RUNNER.get_or_init(|| {
        if std::env::var_os("LSC_QEMU_AARCH64_RUNS").is_none() {
            let directory = scratch("arm64-probe");
            let probe = directory.join("selfcheck");
            let words = ["--target".to_string(), ARM64_LINUX.to_string()];
            let built = build(&words, SELFCHECK, &probe).unwrap();
            assert!(
                built.status.success(),
                "{SELFCHECK} for {ARM64_LINUX}: {}\n{}",
                built.status,
                lossy(&built.stderr)
            );
            match Command::new(&probe).stdin(Stdio::null()).output() {
                Ok(_) => return Some(Arm64Runner::Directly),
                Err(error) if error.raw_os_error() == Some(8) => {}
                Err(error) => panic!("{}: {error}", probe.display()),
            }
        }
        for qemu in ["qemu-aarch64", "qemu-aarch64-static"] {
            match Command::new(qemu).arg("--version").stdin(Stdio::null()).output() {
                Ok(_) => return Some(Arm64Runner::Through(qemu)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("{qemu}: {error}"),
            }
        }
        None
    })
}

/// The runner for `test`, or null where nothing here runs arm64 code and
/// nothing says it should, after a line that says `test` skips its runs.
/// Where `arm64_promised` says the host runs it, null is a failure.
fn arm64_or_skip(test: &str) -> Option<Arm64Runner> {
    let runner = arm64_runner();
    if runner.is_none() {
        if let Some(name) = arm64_promised() {
            panic!("{test}: nothing here runs arm64 Linux code, and {name} says this host runs it");
        }
        eprintln!(
            "{test}: skipped its arm64 runs: this host runs no arm64 Linux code (no binfmt_misc entry, no qemu-aarch64 on PATH)"
        );
    }
    runner
}

/// A run of `program`, built for `ARM64_LINUX`, by `runner`, as `run` runs
/// a native one: in the repository, with no arguments, no stdin and in a
/// process group of its own, its CPU time limited to `ARM64_LIMIT`.
/// Under qemu-user the program's SIGKILL of itself kills qemu, so the run
/// ends by that signal either way.
fn run_arm64(runner: Arm64Runner, program: &Path) -> Result<Output, String> {
    let mut command = match runner {
        Arm64Runner::Directly => Command::new(program),
        Arm64Runner::Through(qemu) => {
            let mut command = Command::new(qemu);
            command.arg(program);
            command
        }
    };
    cpu_limit::run_group(command.current_dir(root()).stdin(Stdio::null()), ARM64_LIMIT)
}

/// The words of a build for `target`, after `words`.
fn for_target(words: &[&str], target: &str) -> Vec<String> {
    words.iter().copied().chain(["--target", target]).map(str::to_string).collect()
}

/// Part 8, the planted programs: each of `PLANTED`, built for
/// `ARM64_LINUX` with the planted prover bug and `--checked-bounds`, stops
/// by SIGKILL with its site and check where this host runs arm64 code;
/// built with the plant alone it holds no check's line. For `ARM64_MACOS`
/// each checked build holds a check's line with its site, and each built
/// with the plant alone holds none.
#[test]
fn a_planted_prover_bug_stops_at_each_check_on_arm64() {
    let runner = arm64_or_skip("a_planted_prover_bug_stops_at_each_check_on_arm64");
    let directory = scratch("planted-arm64");
    let plant = "--plant-prover-bug";
    let mut ran = 0;
    for (source, site) in PLANTED {
        let name = stem(source);
        for target in [ARM64_LINUX, ARM64_MACOS] {
            let words = for_target(&[plant, FLAG], target);
            let out = directory.join(format!("{name}.{target}.checked"));
            let built = build(&words, source, &out).unwrap();
            assert!(
                built.status.success(),
                "{source}, `{}`: {}\n{}",
                words.join(" "),
                built.status,
                lossy(&built.stderr)
            );
            assert!(
                holds_site_line(&std::fs::read(&out).unwrap()),
                "{source}, `{}`: no check's line with its site",
                words.join(" ")
            );
            if let (Some(runner), true) = (runner, target == ARM64_LINUX) {
                let output = run_arm64(runner, &out).unwrap();
                let stderr = lossy(&output.stderr);
                let line = format!("{REPORT}{}{site}", file_name(source));
                assert_eq!(
                    output.status.signal(),
                    Some(9),
                    "{source}, `{}`, run {runner:?}: not stopped by SIGKILL\n{stderr}",
                    words.join(" ")
                );
                assert!(
                    stderr
                        .lines()
                        .any(|text| text.starts_with(&line) && text.contains("compiler (prover) bug")),
                    "{source}, `{}`, run {runner:?}: no line that starts `{line}`:\n{stderr}",
                    words.join(" ")
                );
                ran += 1;
            }
            let words = for_target(&[plant], target);
            let out = directory.join(format!("{name}.{target}.planted"));
            let built = build(&words, source, &out).unwrap();
            assert!(
                built.status.success(),
                "{source}, `{}`: {}\n{}",
                words.join(" "),
                built.status,
                lossy(&built.stderr)
            );
            assert!(
                !holds_site_line(&std::fs::read(&out).unwrap()),
                "{source}, `{}`, built without `{FLAG}`, holds a check's line",
                words.join(" ")
            );
        }
    }
    if let Some(runner) = runner {
        eprintln!(
            "a_planted_prover_bug_stops_at_each_check_on_arm64: {ran} programs stopped, run {runner:?}"
        );
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// Part 8's sample of tests/programs: every `ARM64_SAMPLE`th program,
/// sorted, from the first.
fn arm64_sample() -> Vec<String> {
    programs().into_iter().step_by(ARM64_SAMPLE).collect()
}

/// Part 8, tests/programs: every `ARM64_SAMPLE`th program, sorted, from
/// the first, and of those every `ARM64_SHARDS`th from the `shard`th, as
/// part 2 runs it but built for `ARM64_LINUX` and run by this host's
/// arm64 runner.
fn arm64_programs_shard(shard: usize) {
    let what = format!("arm64 programs shard {shard}");
    let Some(runner) = arm64_or_skip(&what) else {
        return;
    };
    let sources = shard_of(arm64_sample(), shard, ARM64_SHARDS);
    let run = |program: &Path| run_arm64(runner, program);
    programs_run_as_plain(&what, sources, &["--target", ARM64_LINUX], Part::Arm64Programs, &run);
}

/// Part 8, `lsc build`: with `--checked-bounds` and without, in one cache
/// home, plain, checked and plain again, an `ARM64_LINUX` build of
/// selfcheck.lsc says so of itself where this host runs it, and the
/// checked one alone holds a check's line; so does an `ARM64_MACOS` build.
#[test]
fn lsc_build_passes_the_flag_on_to_an_arm64_build() {
    let runner = arm64_or_skip("lsc_build_passes_the_flag_on_to_an_arm64_build");
    let directory = scratch("commands-arm64");
    let home = directory.join("cache");
    for (round, flags) in [&[][..], &[FLAG][..], &[][..]].into_iter().enumerate() {
        let want = if flags.is_empty() { "plain" } else { "checked" };
        for target in [ARM64_LINUX, ARM64_MACOS] {
            let words = for_target(flags, target);
            let out = directory.join(format!("selfcheck-{target}-{round}"));
            let built = in_home(
                Command::new(lsc()).arg("build").args(&words).arg(SELFCHECK).arg("-o").arg(&out),
                &root(),
                &home,
            );
            let what = format!("round {round}, lsc build {}", words.join(" "));
            assert!(built.status.success(), "{what}: {}\n{}", built.status, lossy(&built.stderr));
            let sited = holds_site_line(&std::fs::read(&out).unwrap());
            assert_eq!(sited, !flags.is_empty(), "{what}: holds a check's line: {sited}");
            if let (Some(runner), true) = (runner, target == ARM64_LINUX) {
                let ran = run_arm64(runner, &out).unwrap();
                assert_eq!(said(&format!("{what}, run {runner:?}"), &ran), want);
            }
        }
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// Part 8, the default: part 6's program, built for `ARM64_LINUX` and
/// `ARM64_MACOS` with `--dev`, holds the checks with no flag, as on x86_64
/// Linux (checked_bounds.lsc, `checkedBoundsByDefault`); a plain build and
/// a `--dev` build with `--no-checked-bounds` hold none; and each arm64
/// Linux one prints 10 where this host runs it.
#[test]
fn arm64_dev_builds_check_by_default() {
    let runner = arm64_or_skip("arm64_dev_builds_check_by_default");
    let directory = scratch("default-arm64");
    let home = directory.join("cache");
    for target in [ARM64_LINUX, ARM64_MACOS] {
        for (name, flags, on) in [
            ("plain", &[][..], false),
            ("dev", &["--dev"][..], true),
            ("dev-off", &["--dev", NO_FLAG][..], false),
        ] {
            let words = for_target(flags, target);
            let out = directory.join(format!("proven-{target}-{name}"));
            let built = in_home(
                Command::new(lsc()).arg("build").args(&words).arg(PROVEN).arg("-o").arg(&out),
                &root(),
                &home,
            );
            let what = format!("lsc build {} {PROVEN}", words.join(" "));
            assert!(built.status.success(), "{what}: {}\n{}", built.status, lossy(&built.stderr));
            assert_eq!(
                holds_site_line(&std::fs::read(&out).unwrap()),
                on,
                "{what}: {}",
                if on { "holds no check, where checks are on by default" } else { "holds a check" }
            );
            if let (Some(runner), true) = (runner, target == ARM64_LINUX) {
                let ran = run_arm64(runner, &out).unwrap();
                assert!(
                    ran.status.success() && ran.stdout == b"10\n",
                    "{what}'s run {runner:?}: {}\nstdout:\n{}stderr:\n{}",
                    ran.status,
                    lossy(&ran.stdout),
                    lossy(&ran.stderr)
                );
            }
        }
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// A test for each shard of a part: `$test` runs `$check($shard)`, and the
/// constant `$listed` lists the shards, for
/// `the_shards_take_each_program_once`.
macro_rules! shard_tests {
    ($listed:ident, $check:ident; $($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that these tests take.
        const $listed: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                $check($shard);
            }
        )*
    };
}

shard_tests!(SCHEDULED_SHARD_TESTS, scheduled_shard;
    scheduled_programs_run_bounds_checked_as_plain_shard_0: 0,
    scheduled_programs_run_bounds_checked_as_plain_shard_1: 1,
    scheduled_programs_run_bounds_checked_as_plain_shard_2: 2,
    scheduled_programs_run_bounds_checked_as_plain_shard_3: 3,
);

shard_tests!(PROGRAMS_SHARD_TESTS, programs_shard;
    programs_run_bounds_checked_as_plain_shard_0: 0,
    programs_run_bounds_checked_as_plain_shard_1: 1,
    programs_run_bounds_checked_as_plain_shard_2: 2,
    programs_run_bounds_checked_as_plain_shard_3: 3,
    programs_run_bounds_checked_as_plain_shard_4: 4,
    programs_run_bounds_checked_as_plain_shard_5: 5,
    programs_run_bounds_checked_as_plain_shard_6: 6,
    programs_run_bounds_checked_as_plain_shard_7: 7,
    programs_run_bounds_checked_as_plain_shard_8: 8,
    programs_run_bounds_checked_as_plain_shard_9: 9,
    programs_run_bounds_checked_as_plain_shard_10: 10,
    programs_run_bounds_checked_as_plain_shard_11: 11,
    programs_run_bounds_checked_as_plain_shard_12: 12,
    programs_run_bounds_checked_as_plain_shard_13: 13,
    programs_run_bounds_checked_as_plain_shard_14: 14,
    programs_run_bounds_checked_as_plain_shard_15: 15,
    programs_run_bounds_checked_as_plain_shard_16: 16,
    programs_run_bounds_checked_as_plain_shard_17: 17,
    programs_run_bounds_checked_as_plain_shard_18: 18,
    programs_run_bounds_checked_as_plain_shard_19: 19,
    programs_run_bounds_checked_as_plain_shard_20: 20,
    programs_run_bounds_checked_as_plain_shard_21: 21,
    programs_run_bounds_checked_as_plain_shard_22: 22,
    programs_run_bounds_checked_as_plain_shard_23: 23,
);

shard_tests!(ARM64_SHARD_TESTS, arm64_programs_shard;
    arm64_programs_run_bounds_checked_as_plain_shard_0: 0,
    arm64_programs_run_bounds_checked_as_plain_shard_1: 1,
    arm64_programs_run_bounds_checked_as_plain_shard_2: 2,
    arm64_programs_run_bounds_checked_as_plain_shard_3: 3,
    arm64_programs_run_bounds_checked_as_plain_shard_4: 4,
    arm64_programs_run_bounds_checked_as_plain_shard_5: 5,
    arm64_programs_run_bounds_checked_as_plain_shard_6: 6,
    arm64_programs_run_bounds_checked_as_plain_shard_7: 7,
);

/// The tests of each part take each of its programs once: one test for
/// each shard of `0..SCHEDULED_SHARDS`, `0..PROGRAMS_SHARDS` and
/// `0..ARM64_SHARDS`, none empty, and those shards hold each program once.
#[test]
fn the_shards_take_each_program_once() {
    fn each_once(tests: &[usize], shards: usize, all: Vec<String>) {
        assert_eq!(tests, (0..shards).collect::<Vec<_>>());
        assert!(
            tests.iter().all(|&shard| !shard_of(all.clone(), shard, shards).is_empty()),
            "an empty shard of {shards}"
        );
        let mut taken: Vec<String> =
            tests.iter().flat_map(|&shard| shard_of(all.clone(), shard, shards)).collect();
        taken.sort_unstable();
        let mut sorted = all;
        sorted.sort_unstable();
        assert_eq!(taken, sorted, "the {shards} shards do not take each program once");
    }
    each_once(
        SCHEDULED_SHARD_TESTS,
        SCHEDULED_SHARDS,
        SCHEDULED.iter().map(|path| path.to_string()).collect(),
    );
    each_once(PROGRAMS_SHARD_TESTS, PROGRAMS_SHARDS, programs());
    each_once(ARM64_SHARD_TESTS, ARM64_SHARDS, arm64_sample());
}

/// `ALLOWED` names each program and part once, sorted by path, each in
/// the part that runs it, and each with an issue.
#[test]
fn the_allow_list_names_real_programs() {
    let pairs: Vec<(&str, u8)> = ALLOWED.iter().map(|(path, part, _)| (*path, *part as u8)).collect();
    let mut sorted = pairs.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(pairs, sorted, "ALLOWED: keep the lines sorted by path, each path and part once");
    let all = programs();
    let sample = arm64_sample();
    for (path, part, issue) in ALLOWED {
        let runs = match part {
            Part::Scheduled => SCHEDULED.contains(path),
            Part::Programs => all.iter().any(|program| program == path),
            Part::Arm64Programs => sample.iter().any(|program| program == path),
        };
        assert!(runs, "ALLOWED: {path} is not one of part {part:?}'s programs");
        assert!(*issue > 0, "ALLOWED: {path} needs its issue");
    }
}

/// The shard fails a real stop: index.lsc built with the planted prover
/// bug and `--checked-bounds`, against a plain run that printed nothing,
/// gives a failure that starts with the check's line, and one that
/// `ALLOWED` cannot excuse.
#[test]
fn a_planted_stop_fails_the_shard() {
    let (source, site) = PLANTED[0];
    let directory = scratch("planted-shard");
    let words = ["--plant-prover-bug", FLAG].map(str::to_string);
    let out = directory.join("index.checked");
    let built = build(&words, source, &out).unwrap();
    assert!(built.status.success(), "{source}: {}\n{}", built.status, lossy(&built.stderr));
    let plain = Output { status: std::process::ExitStatus::from_raw(0), stdout: vec![], stderr: vec![] };
    let found = difference(source, &words, &plain, &run(&out)).expect("the planted stop went unseen");
    assert!(!found.excusable, "ALLOWED could excuse the planted stop:\n{}", found.text);
    let head = format!(
        "{source} built with `{}`: a check stopped it, a compiler (prover) bug: {REPORT}{}{site}",
        words.join(" "),
        file_name(source)
    );
    assert!(found.text.starts_with(&head), "not a stop by a check:\n{}", found.text);
    let mut failures = Vec::new();
    settle(Some(1), source, vec![found], &mut failures);
    assert_eq!(failures.len(), 1, "an allowed program's stop by a check must fail");
    std::fs::remove_dir_all(&directory).ok();
}

/// The llvm-objdump that reads part 7's executables: `LSC_OBJDUMP`, else
/// the one beside clang (`CC`, else `clang` on `PATH`), as
/// tests/compiler_lsc_code_shapes.rs finds it. A missing tool fails the
/// test.
fn llvm_objdump() -> String {
    let objdump = match std::env::var("LSC_OBJDUMP") {
        Ok(path) => path,
        Err(_) => {
            let clang = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
            let output = Command::new(&clang).arg("-print-prog-name=llvm-objdump").output().unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
    };
    let runs = Command::new(&objdump).arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(runs, "`{objdump}`, clang's llvm-objdump, does not run; set LSC_OBJDUMP");
    objdump
}

/// Part 7's programs: a name, the source, what it prints, the recursive
/// function it reads and the mnemonic of its checked op, or None for an
/// index. Each function makes a call after its check, so the values live
/// at the check live across a call of its own anyway; what the check may
/// not add is a slot for its own values or for those its stop's calls
/// would hold.
const FRAMES: &[(&str, &str, &str, &str, Option<&str>)] = &[
    (
        "sub",
        "fn down(n: int in 0..1000) -> int:\n  if n == 0: return 0\n  down(n - 1).add(1, wrap)\n\nfn main[log]():\n  log(down(1000).text())\n",
        "1000\n",
        "down",
        Some("sub"),
    ),
    (
        "add",
        "fn up(n: int in 0..1000) -> int:\n  if n >= 999: return n\n  up(n + 1).add(1, wrap)\n\nfn main[log]():\n  log(up(0).text())\n",
        "1998\n",
        "up",
        Some("add"),
    ),
    (
        "mul",
        "fn grow(n: int in 1..1000, k: int in 2..3) -> int:\n  if n >= 300: return n\n  grow(n * k, k).add(1, wrap)\n\nfn main[log]():\n  log(grow(1, 2).text())\n",
        "521\n",
        "grow",
        Some("imul"),
    ),
    (
        "index",
        "fn walk(xs: List<int>, i: int in 0..1000) -> int:\n  if i >= xs.length() or i >= 999: return 0\n  xs[i].add(walk(xs, i + 1), wrap)\n\nfn main[log]():\n  mut xs: List<int> = []\n  let i = 0\n  while i < 100:\n    now xs.push(i)\n    now i = i + 1\n  log(walk(xs, 0).text())\n",
        "4950\n",
        "walk",
        None,
    ),
];

/// `source`, written to `directory` as `name`.lsc, built with lsc's
/// release build, `--no-traps` (which gives each function a symbol) and
/// `words`, run, and checked to print `expected`: the instructions of
/// `function`, each its mnemonic and operands as llvm-objdump prints them
/// joined by single spaces, from its symbol's address to its end, its
/// out-of-line stops included.
fn function_code(
    directory: &Path,
    name: &str,
    words: &[&str],
    source: &str,
    expected: &str,
    function: &str,
) -> Vec<String> {
    let path = directory.join(format!("{name}.lsc"));
    std::fs::write(&path, source).unwrap();
    let executable = directory.join(name);
    let what = format!("{name}, `lsc build --no-traps {}`", words.join(" "));
    let built = cpu_limit::run(
        Command::new(lsc())
            .current_dir(root())
            .stdin(Stdio::null())
            .env("LSC_FRONT_DOOR", "off")
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .args(["build", "--no-traps"])
            .args(words)
            .arg(&path)
            .arg("-o")
            .arg(&executable),
        LIMIT,
    )
    .unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(built.status.success(), "{what}: {}\n{}", built.status, lossy(&built.stderr));
    let ran = run(&executable).unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(ran.status.success(), "{what}: its run: {}\n{}", ran.status, lossy(&ran.stderr));
    assert_eq!(lossy(&ran.stdout), expected, "{what}: its run");
    let dump = Command::new(llvm_objdump())
        .arg("--syms")
        .arg(format!("--disassemble-symbols={function}"))
        .arg("--no-show-raw-insn")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(dump.status.success(), "{what}: {}", lossy(&dump.stderr));
    let text = lossy(&dump.stdout);
    // The function's symbol: `<address> <flags> F .text <size> <name>`.
    let (start, size) = text
        .lines()
        .find_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.last() != Some(&function) || !words.contains(&".text") {
                return None;
            }
            let start = u64::from_str_radix(words.first()?, 16).ok()?;
            let size = u64::from_str_radix(words.get(words.len().checked_sub(2)?)?, 16).ok()?;
            Some((start, size))
        })
        .unwrap_or_else(|| panic!("{what}: no symbol `{function}` in\n{text}"));
    // An instruction's line is `  <hex address>:<spaces>\t<mnemonic>\t...`.
    let found: Vec<String> = text
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter_map(|(address, rest)| Some((u64::from_str_radix(address.trim(), 16).ok()?, rest)))
        .filter(|(address, _)| *address >= start && *address < start.saturating_add(size))
        .map(|(_, rest)| rest.split_whitespace().collect::<Vec<_>>().join(" ").replace(", ", ","))
        .filter(|line| !line.is_empty())
        .collect();
    assert!(!found.is_empty(), "{what}: no instructions of `{function}` in\n{text}");
    found
}

/// Whether `line`, an instruction as `function_code` gives it, writes
/// %rsp, its last operand: `subq $0x10,%rsp`.
fn moves_rsp(line: &str) -> bool {
    line.ends_with(",%rsp")
}

/// The frame `code` sets: the bytes of its first `sub $N,%rsp`, and its
/// pushes, in order; or why it has none, which fails the test, so that a
/// change in how llvm-objdump prints them can't leave nothing compared.
fn frame_of(code: &[String]) -> Result<(u64, Vec<&str>), String> {
    let bytes = code
        .iter()
        .filter(|line| line.starts_with("sub") && moves_rsp(line))
        .find_map(|line| {
            let operand = line.split_once(' ')?.1.strip_suffix(",%rsp")?;
            u64::from_str_radix(operand.strip_prefix("$0x")?, 16).ok()
        })
        .ok_or_else(|| "no `sub $N,%rsp`".to_string())?;
    let pushes: Vec<&str> = code.iter().map(String::as_str).filter(|line| line.starts_with("push")).collect();
    if pushes.is_empty() {
        return Err("no push".to_string());
    }
    Ok((bytes, pushes))
}

/// The instructions of `code` whose mnemonic starts with `op` (`add`,
/// `sub`, `imul`), sorted, but for those that move %rsp, which set or end
/// the frame. Sorted, since the checked op may be placed elsewhere: after
/// the frame is set, where the plain build computes it before.
fn ops_of<'a>(code: &'a [String], op: &str) -> Vec<&'a str> {
    let mut found: Vec<&str> =
        code.iter().map(String::as_str).filter(|line| line.starts_with(op) && !moves_rsp(line)).collect();
    found.sort();
    found
}

/// How many of `code`'s instructions are `jo`s.
fn overflow_jumps(code: &[String]) -> usize {
    code.iter().filter(|line| line.starts_with("jo ")).count()
}

/// Part 7: a check takes no frame slot and computes nothing twice.
/// For each of `FRAMES`, the recursive function built with
/// `--checked-bounds` has its plain build's frame, the same pushes and the
/// same `sub $N,%rsp` (a build missing either fails, as nothing would be
/// compared); a checked `+`, `-` or `*` is its plain build's op once, with
/// as many of that op as the plain build has, and a `jo` right after it,
/// to the out-of-line stop. Before, the stop's calls counted as
/// calls its values lived across, which took each of them into the frame
/// (`down`'s 16 bytes became 48), and the `-` was computed again for its
/// overflow flag.
#[test]
fn a_check_takes_no_frame_slot_and_computes_nothing_twice() {
    let directory = scratch("frames");
    let mut failures = Vec::new();
    for (name, source, expected, function, op) in FRAMES {
        let plain = function_code(&directory, &format!("{name}-plain"), &[], source, expected, function);
        let checked =
            function_code(&directory, &format!("{name}-checked"), &[FLAG], source, expected, function);
        let both =
            format!("plain `{function}`:\n  {}\nchecked:\n  {}", plain.join("\n  "), checked.join("\n  "));
        match (frame_of(&plain), frame_of(&checked)) {
            (Ok(plain_frame), Ok(checked_frame)) if plain_frame == checked_frame => {}
            (Ok(plain_frame), Ok(checked_frame)) => failures.push(format!(
                "{name}: the checked `{function}`'s frame is {:#x} bytes after {:?}, the plain one's {:#x} after {:?}\n{both}",
                checked_frame.0, checked_frame.1, plain_frame.0, plain_frame.1
            )),
            (plain_frame, checked_frame) => failures.push(format!(
                "{name}: a frame to compare is missing: plain {plain_frame:?}, checked {checked_frame:?}\n{both}"
            )),
        }
        if checked.len() <= plain.len() {
            failures.push(format!("{name}: the checked `{function}` checks nothing\n{both}"));
        }
        let Some(op) = op else { continue };
        if ops_of(&plain, op) != ops_of(&checked, op) {
            failures.push(format!(
                "{name}: the checked `{function}` computes {:?}, the plain one {:?}\n{both}",
                ops_of(&checked, op),
                ops_of(&plain, op)
            ));
        }
        if overflow_jumps(&checked) != overflow_jumps(&plain) + 1 {
            failures.push(format!(
                "{name}: the checked `{function}` has {} `jo`s, the plain one {}: one more is the check's\n{both}",
                overflow_jumps(&checked),
                overflow_jumps(&plain)
            ));
        }
        let unchecked = checked.windows(2).any(|pair| pair[1].starts_with("jo ") && !pair[0].starts_with(op));
        if unchecked {
            failures.push(format!("{name}: a `jo` in the checked `{function}` follows no `{op}`\n{both}"));
        }
    }
    assert!(failures.is_empty(), "{} failures:\n\n{}", failures.len(), failures.join("\n\n"));
    std::fs::remove_dir_all(&directory).ok();
}
