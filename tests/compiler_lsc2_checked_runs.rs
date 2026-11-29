//! lsc2's checked heap in every CI run: the
//! programs CI already holds lsc2 to, built
//! again with `--checked-heap` (compiler/lsc2/checked_heap.lsc). A count
//! operation on a freed block or one with no references then stops the
//! run with the heap's report, and a read of freed bytes that reaches the
//! output reads poison, in every CI run, rather than as a rare crash that
//! a rerun passes.
//!
//! 1. Each of `SCHEDULED` (tests/support/scheduled.rs, which
//!    tests/compiler_lsc2_n9.rs compares with the Rust lsc's builds), built
//!    with `lsc2 --scheduled --checked-heap=widen:<seed>` for each of
//!    `SEEDS`, runs as its plain `lsc2 --scheduled` build does: the same
//!    stdout, the same stderr (less the checked build's last line, its count
//!    of live blocks, once it writes one) and the same exit status. Widening spins
//!    after the releases where tasks race (checked_heap.lsc, `widenOps`),
//!    so a race seen before lands in its window far more often.
//! 2. Each program in tests/programs that lsc2 builds, built with `lsc2
//!    --checked-heap` and its `// build:` flags, runs as its plain lsc2
//!    build does (less the same last line, as in part 1), as
//!    tests/compiler_lsc2_compare.rs's part 5 holds its
//!    `--regalloc off` builds. A program lsc2 refuses, saying why, is left
//!    out; one it builds plain but not checked fails, and so does a plain
//!    build that fails by a signal or says nothing, or a shard with no
//!    program lsc2 builds.
//!
//! 3. Each program of part 2 is built a third time, with lsc2's
//!    `--text-offset` (compiler/
//!    lsc2/text_offset.lsc) and its `// build:` flags, and runs as its
//!    plain build does. Under that flag each text that lsc2's main
//!    allocators make (text_offset.lsc lists them, and those left at 0)
//!    starts a word into its buffer, after a canary, so a reader or writer
//!    that drops a text's offset prints the canary or loses bytes; split pieces
//!    make offsets in plain builds too.
//!    tests/programs/text-offset-cases.lsc holds the cases reviewers named; the cases of pieces are in
//!    tests/programs/split-shares.lsc.
//! 4. The test programs of the libraries `OFFSET_LIBRARIES` lists (lib/json,
//!    lib/jsonpath and lib/ot; each its `tests` folder), built with
//!    `--text-offset`, pass, and take no more than
//!    `OFFSET_SLOWDOWN` times their plain build's CPU time (plus
//!    `OFFSET_SLACK`):
//!    a text with an offset that a library copies per token, as `s.bytes()`
//!    did in lib/ot's `x.bytes().length()` before that was fixed, makes it
//!    quadratic, which a time bound fails here rather than in a perf run.
//!
//! A failure names the program, the build's words (the seed among them)
//! and both runs, and says first when the checked heap stopped it. A
//! program on `ALLOWED` for a part differs there for a bug filed as its
//! issue: a run that ended and only printed or exited otherwise is printed,
//! not failed; a stop by the checked heap, a signal, a run past its limit
//! or a refused build still fails, and so does a listed program that runs
//! as its plain build does, until its line goes. `a_planted_bug_fails_the_shard`
//! checks that a real stop fails. Each part is split into shards
//! (`SCHEDULED_SHARDS`, `PROGRAMS_SHARDS`), which nextest and our CI's
//! slices run at once. Builds and runs go through tests/cpu_limit/, so a
//! child killed by a fault signal fails with its crash marker, and lsc2 is the shared build (tests/support/lsc2.rs).

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

#[path = "support/scheduled.rs"]
mod scheduled;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use scheduled::SCHEDULED;
use shared_lsc2::{cpu_limit, lsc2};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// The seeds of `--checked-heap=widen:<seed>` for part 1 ☑️: a seed fixes
/// which releases spin and for how long, not the interleaving, so three
/// fixed seeds give three different sets of windows on every run, and a
/// failure names the seed that found it. Each costs one more build and
/// run of each scheduled program; the nightly job is where fresh seeds go.
const SEEDS: [u32; 3] = [1, 2, 3];

/// The CPU time one build or one run may take. A build takes 1.5 to 3 s
/// (tests/compiler_lsc2_compare.rs), and tests/compiler_lsc2_n9.rs gives
/// a scheduled program's run 40 s; a checked run poisons each freed block
/// and spins where it widens, so it gets more. A run stopped at its limit
/// is a failure that says so, not a hung test.
const LIMIT: Duration = Duration::from_secs(60);

/// The start of the checked heap's report, the one line it writes on
/// stderr before it stops the program with SIGKILL (checked_heap.lsc,
/// `heapFault`).
const REPORT: &str = "lsc: checked heap: ";

/// The two parts of the test, for `ALLOWED`: a program in tests/programs
/// that `SCHEDULED` names too runs in both.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Scheduled,
    Programs,
}

/// The programs, by path in the repository, sorted, and part, that run
/// otherwise under the checked heap today for a bug filed as the issue
/// beside each. A difference in what they print or the status they exit
/// with is printed, not failed (`Found::excusable`); anything else still
/// fails. A new one goes here only with its issue, never silently, and a
/// race that fails only sometimes goes on no list: a listed program that
/// runs as its plain build does fails, as tests/compiler_lsc2_compare.rs's
/// `UNMATCHED` does. Of the six programs that check that `mem.taken()`
/// stays flat across a loop that frees what it allocates, five run
/// as their plain builds do since the checked heap leaves its quarantine
/// out of `mem.taken()`; string-bytes-frees.lsc still prints `false` for
/// two of its nine loops.
const ALLOWED: &[(&str, Part, u32)] = &[("tests/programs/string-bytes-frees.lsc", Part::Programs, 3599)];

/// How many tests share part 1, so that nextest runs them at once and no
/// one of them is a run's long pole. On a CI host on Nov 8 2026, as 8 shards
/// of 5 or 6 programs, they took 59 to 116 s each, 607 s in all, at a load
/// of 28 to 80 on 64 cores, and 95 to 175 s, 913 s in all, at 49 to 98.
/// Uncrowded, our CI's long tests take a median 0.4 times their crowded
/// time, so 12
/// shards of 3 or 4 keep each under a budget of a minute on a quiet
/// host.
const SCHEDULED_SHARDS: usize = 12;

/// How many tests share part 2. On that host then, as 32 shards of about 15
/// programs, they took 57 to 94 s each, 2,296 s in all, about 4.7 s a
/// program for two builds and two runs, and 108 to 173 s, 4,510 s in all,
/// on the busier host; 48 shards of about 10 keep each under the same
/// budget.
///
/// Part 3's build and run of each program with `--text-offset` share
/// part 2's shards and its plain run: three builds and three runs where
/// there were two, half as much work again; 72 shards of about 8 keep each
/// near the budget.
const PROGRAMS_SHARDS: usize = 72;

/// Part 4's libraries, by folder in the repository, whose `tests` folder
/// is a program. Part 4 runs lib/json/tests, which prints 'json cases
/// passed' on success and returns an error when a check fails, and the
/// tests of lib/jsonpath and lib/ot, which read through lib/json's `Doc`.
/// They are those that read text per token or lookup, where a copy of a
/// text with an offset went quadratic in a canary build: lib/jsonpath's 0.49 s plain took 46.5 s and
/// lib/ot's 10.2 s plain ran past 120 s (a build host, Nov 15), when
/// lib/json copied a source with an offset per lookup and string decode. A
/// `Bytes` that carries its text's offset copies
/// nothing, so they came back: on a build host, Nov 26, lib/jsonpath's
/// tests took 0.15 s of CPU time both ways and lib/ot's 5.9 s both ways.
const OFFSET_LIBRARIES: [&str; 3] = ["lib/json", "lib/jsonpath", "lib/ot"];

/// Part 4's bound on a library's tests built with `--text-offset`: at most
/// this many times its plain build's run's CPU time ☑️, plus
/// `OFFSET_SLACK`. CPU time, not the clock, which the tests beside it
/// stretch (tests/cpu_limit/mod.rs, `run_timed`). The offset itself costs
/// a shift and an add per read (lib/ot's 9.9 s took 11.9 s, a build host,
/// Nov 14); a quadratic copy took the times above. Three times keeps a margin
/// for hyperthreads that stretch one run's CPU time more than the other's,
/// and still fails such a copy.
const OFFSET_SLOWDOWN: u32 = 3;

/// Part 4's slack, in CPU time, for a run so short that start-up is most
/// of it: lib/json's tests take about 7 ms.
const OFFSET_SLACK: Duration = Duration::from_millis(500);

/// Part 4's CPU limit for one library's run: Part 4 gives each library
/// run 300 seconds of CPU time. It is sized for lib/ot's
/// (`OFFSET_LIBRARIES`): about 6 s built with `--text-offset` on a quiet
/// host, and our CI's hosts stretch CPU time 3.6 to 4.7 times and more
/// (`LIMIT`'s note), past `LIMIT`.
const LIBRARY_LIMIT: Duration = Duration::from_secs(300);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory =
        target_tmpdir().join("compiler-lsc2-checked-runs").join(format!("{name}-{}", std::process::id()));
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
/// repository, such as `--memory 8_mib --stack 4_mib`,
/// which lsc2 takes before the path.
fn build_flags(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    text.lines()
        .filter_map(|line| comments::directive(line, " build:"))
        .flat_map(|flags| flags.split_whitespace().map(str::to_string))
        .collect()
}

/// Every `shards`th item of `items` from the `shard`th, as
/// tests/compiler_lsc2_n9.rs's shards take theirs.
fn shard_of<T>(items: Vec<T>, shard: usize, shards: usize) -> Vec<T> {
    items.into_iter().skip(shard).step_by(shards).collect()
}

/// The file name of `path` without `.lsc`.
fn stem(path: &str) -> String {
    Path::new(path).file_stem().unwrap().to_string_lossy().into_owned()
}

/// lsc2's build of `source`, relative to the repository, into `out`, with
/// `words` before the source: its output, or why it was stopped. A dev
/// build (`--dev`), since the programs print, which lsc2's own form, a prod
/// build without it, refuses.
fn build(words: &[String], source: &str, out: &Path) -> Result<Output, String> {
    cpu_limit::run(
        Command::new(lsc2())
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

/// A run of `program` in the repository, with no stdin and in a process
/// group of its own that ends with it: its output, or why it was stopped.
fn run(program: &Path) -> Result<Output, String> {
    cpu_limit::run_group(Command::new(program).current_dir(root()).stdin(Stdio::null()), LIMIT)
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// One thing wrong with a program's checked build or run.
struct Found {
    /// Whether `ALLOWED` may excuse it: a checked run that ended by itself,
    /// with no report from the checked heap and no signal, and differs
    /// from its plain build's run only in what it printed or the status it
    /// exited with.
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

/// `stderr` without its last line when that line is the count of blocks
/// still live that a checked build, scheduled or not, writes as it ends by
/// itself, `heap: <n> blocks live`, n a signed decimal, which its plain build never writes. The
/// shard compares what the program prints; the count is the leak check's
/// (tests/compiler_lsc2_checked_heap.rs, `KNOWN_LEAKS`).
fn without_live_count(stderr: &[u8]) -> &[u8] {
    let Some(body) = stderr.strip_suffix(b" blocks live\n") else { return stderr };
    let start = body.iter().rposition(|&byte| byte == b'\n').map_or(0, |at| at + 1);
    let Some(count) = body[start..].strip_prefix(b"heap: ") else { return stderr };
    let digits = count.strip_prefix(b"-").unwrap_or(count);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return stderr;
    }
    &stderr[..start]
}

/// Where `checked`, the run of `source` built with `words`, differs from
/// `plain`, the run of its plain build, or writes the checked heap's
/// report, or None. The report counts wherever it starts on stderr:
/// `heapFault` writes no newline before it, so after a part of a line it
/// starts none. A checked build's count of live blocks
/// (`without_live_count`) is left out of the comparison. Both apply only
/// where `words` build with the checked heap (`checks_heap`): a
/// `--text-offset` build (part 3) writes neither, so its stderr is
/// compared byte for byte and a report-shaped line is only a difference.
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
    let heap = checks_heap(words);
    let report =
        if heap { stderr.find(REPORT).map(|at| stderr[at..].lines().next().unwrap_or(REPORT)) } else { None };
    let signal = checked.status.signal();
    let compared = if heap { without_live_count(&checked.stderr) } else { &checked.stderr[..] };
    let same = checked.stdout == plain.stdout && compared == plain.stderr && checked.status == plain.status;
    if same && report.is_none() {
        return None;
    }
    let head = match (report, signal) {
        (Some(line), _) => format!("{what}: the checked heap stopped it: {line}"),
        (None, Some(number)) => format!("{what}: its run ended by signal {number}"),
        (None, None) => format!("{what}: it runs otherwise than its plain build"),
    };
    let text = format!(
        "{head}\n--- plain lsc2 ({})\nstdout:\n{}stderr:\n{}--- checked ({})\nstdout:\n{}stderr:\n{}",
        plain.status,
        lossy(&plain.stdout),
        lossy(&plain.stderr),
        checked.status,
        lossy(&checked.stdout),
        stderr
    );
    Some(Found { excusable: report.is_none() && signal.is_none(), text })
}

/// Whether `words` build with the checked heap: `--checked-heap`, alone or
/// with its `=` settings.
fn checks_heap(words: &[String]) -> bool {
    words.iter().any(|word| word == "--checked-heap" || word.starts_with("--checked-heap="))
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
            "{source} runs under the checked heap as its plain build does: delete its line from ALLOWED (#{issue})"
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

/// `lsc2 --scheduled` for this machine, as tests/compiler_lsc2_n9.rs
/// builds `SCHEDULED` (`lsc2_build_scheduled`): `--scheduled` first, then
/// `source`'s `// build:` flags, such as task-shared-map's `--memory
/// 12_mib`, then the target, with `extra` after.
fn scheduled_words(source: &str, extra: &[String]) -> Vec<String> {
    let mut words = vec!["--scheduled".to_string()];
    words.extend(build_flags(source));
    words.extend(["--target", "x86_64-linux"].map(str::to_string));
    words.extend_from_slice(extra);
    words
}

/// Part 1, for every `SCHEDULED_SHARDS`th program of `SCHEDULED` from the
/// `shard`th: its plain scheduled build, then a checked one for each of
/// `SEEDS`, each run against the plain build's run. Each file name starts
/// with the program's place in `SCHEDULED`, since its folders share names.
fn scheduled_shard(shard: usize) {
    let directory = scratch(&format!("scheduled-{shard}"));
    let mut failures = Vec::new();
    for (index, source) in shard_of(SCHEDULED.iter().enumerate().collect(), shard, SCHEDULED_SHARDS) {
        let name = format!("{index}-{}", stem(source));
        let plain_words = scheduled_words(source, &[]);
        let plain_out = directory.join(format!("{name}.plain"));
        let plain = match build(&plain_words, source, &plain_out) {
            Ok(output) if output.status.success() => run(&plain_out),
            Ok(output) => Err(format!("does not build: {}\n{}", output.status, lossy(&output.stderr))),
            Err(error) => Err(error),
        };
        let plain = match plain {
            Ok(output) => output,
            Err(error) => {
                failures.push(format!("{source} built with `{}`: {error}", plain_words.join(" ")));
                continue;
            }
        };
        let mut found = Vec::new();
        for seed in SEEDS {
            let words = scheduled_words(source, &[format!("--checked-heap=widen:{seed}")]);
            let out = directory.join(format!("{name}.widen-{seed}"));
            match build(&words, source, &out) {
                Ok(output) if output.status.success() => {
                    found.extend(difference(source, &words, &plain, &run(&out)));
                }
                Ok(output) => found.push(Found::fails(format!(
                    "{source}: lsc2 builds it with `{}` but not with `{}`: {}\n{}",
                    plain_words.join(" "),
                    words.join(" "),
                    output.status,
                    lossy(&output.stderr)
                ))),
                Err(error) => {
                    found.push(Found::fails(format!("{source} built with `{}`: {error}", words.join(" "))))
                }
            }
            let _ = std::fs::remove_file(&out);
        }
        let _ = std::fs::remove_file(&plain_out);
        settle(allowed(Part::Scheduled, source), source, found, &mut failures);
    }
    assert!(failures.is_empty(), "{} failures:\n\n{}", failures.len(), failures.join("\n\n"));
}

/// Part 2, for every `PROGRAMS_SHARDS`th program of tests/programs from
/// the `shard`th that lsc2 builds: its plain build and its build with
/// `--checked-heap`, each with its `// build:` flags, the checked run
/// against the plain run. A plain build that lsc2 refuses, saying why on
/// stderr, is left out, as tests/compiler_lsc2_compare.rs's part 5 holds
/// lsc2 to build each program but those its `UNMATCHED` lists. One that
/// fails by a signal or says nothing is a failure, and so is a shard in
/// which lsc2 builds none: an lsc2 that refused every program would
/// otherwise pass every shard.
fn programs_shard(shard: usize) {
    let directory = scratch(&format!("programs-{shard}"));
    let mut failures = Vec::new();
    let mut built = 0;
    for source in shard_of(programs(), shard, PROGRAMS_SHARDS) {
        let name = stem(&source);
        let flags = build_flags(&source);
        let plain_out = directory.join(format!("{name}.plain"));
        let plain = match build(&flags, &source, &plain_out) {
            Ok(output) if output.status.success() => run(&plain_out),
            // lsc2 refuses it, so no CI run holds lsc2's build of it.
            Ok(output) if output.status.signal().is_none() && !output.stderr.trim_ascii().is_empty() => {
                let stderr = lossy(&output.stderr);
                eprintln!("{source}: lsc2 refuses it, so it is left out: {}", stderr.trim_end());
                continue;
            }
            Ok(output) => Err(format!("its build fails and says nothing: {}", output.status)),
            Err(error) => Err(error),
        };
        built += 1;
        let plain = match plain {
            Ok(output) => output,
            Err(error) => {
                failures.push(format!("{source}, plain lsc2: {error}"));
                continue;
            }
        };
        let words: Vec<String> = std::iter::once("--checked-heap".to_string()).chain(flags).collect();
        let out = directory.join(format!("{name}.checked"));
        let found: Vec<Found> = match build(&words, &source, &out) {
            Ok(output) if output.status.success() => {
                difference(&source, &words, &plain, &run(&out)).into_iter().collect()
            }
            Ok(output) => vec![Found::fails(format!(
                "{source}: lsc2 builds it plain but not with `{}`: {}\n{}",
                words.join(" "),
                output.status,
                lossy(&output.stderr)
            ))],
            Err(error) => vec![Found::fails(format!("{source} built with `{}`: {error}", words.join(" ")))],
        };
        let _ = std::fs::remove_file(&out);
        settle(allowed(Part::Programs, &source), &source, found, &mut failures);
        // Part 3: the same program with `--text-offset`, against the same
        // plain run. `ALLOWED` excuses nothing here.
        let words: Vec<String> =
            std::iter::once("--text-offset".to_string()).chain(build_flags(&source)).collect();
        let out = directory.join(format!("{name}.offset"));
        match build(&words, &source, &out) {
            Ok(output) if output.status.success() => {
                if let Some(found) = difference(&source, &words, &plain, &run(&out)) {
                    failures.push(found.text);
                }
            }
            Ok(output) => failures.push(format!(
                "{source}: lsc2 builds it plain but not with `{}`: {}\n{}",
                words.join(" "),
                output.status,
                lossy(&output.stderr)
            )),
            Err(error) => failures.push(format!("{source} built with `{}`: {error}", words.join(" "))),
        }
        let _ = std::fs::remove_file(&plain_out);
        let _ = std::fs::remove_file(&out);
    }
    if built == 0 {
        failures.push(format!("lsc2 refuses every program of shard {shard}"));
    }
    assert!(failures.is_empty(), "{} failures:\n\n{}", failures.len(), failures.join("\n\n"));
}

/// Part 4 for `library`, a folder of `OFFSET_LIBRARIES`: its test
/// program, `<library>/tests`, built plain and with `--text-offset`, each
/// run with that folder as its argument, which a library's tests may read
/// their vectors from: both pass (each program fails on a failed test;
/// their outputs are not compared, since a library's tests may print
/// timings), and the offset build's run takes at most `OFFSET_SLOWDOWN`
/// times the plain run's CPU time plus `OFFSET_SLACK`.
fn library_with_text_offset(library: &str) {
    let directory = scratch(&format!("library-{}", library.replace('/', "-")));
    let program = format!("{library}/tests");
    let mut runs = Vec::new();
    for words in [vec![], vec!["--text-offset".to_string()]] {
        let out = directory.join(if words.is_empty() { "plain" } else { "offset" });
        let built = build(&words, &program, &out)
            .unwrap_or_else(|error| panic!("{program} built with `{}`: {error}", words.join(" ")));
        assert!(
            built.status.success(),
            "{program}: lsc2 does not build it with `{}`: {}\n{}",
            words.join(" "),
            built.status,
            lossy(&built.stderr)
        );
        let (ran, took) = cpu_limit::run_timed(
            Command::new(&out).current_dir(root()).arg(&program).stdin(Stdio::null()),
            LIBRARY_LIMIT,
        )
        .unwrap_or_else(|error| panic!("{program} built with `{}`: its run {error}", words.join(" ")));
        assert!(
            ran.status.success(),
            "{program} built with `{}`: its tests fail: {}\nstdout:\n{}stderr:\n{}",
            words.join(" "),
            ran.status,
            lossy(&ran.stdout),
            lossy(&ran.stderr)
        );
        let _ = std::fs::remove_file(&out);
        runs.push(took);
    }
    let (plain, offset) = (runs[0], runs[1]);
    let bound = plain * OFFSET_SLOWDOWN + OFFSET_SLACK;
    assert!(
        offset <= bound,
        "{library}'s tests built with `--text-offset` took {offset:?} of CPU time, past {bound:?} ({OFFSET_SLOWDOWN} times the plain build's {plain:?}, plus {OFFSET_SLACK:?}): a text with an offset copied per token or lookup?"
    );
}

#[test]
fn json_tests_pass_with_text_offset_in_bounded_time() {
    library_with_text_offset(OFFSET_LIBRARIES[0]);
}

#[test]
fn jsonpath_tests_pass_with_text_offset_in_bounded_time() {
    library_with_text_offset(OFFSET_LIBRARIES[1]);
}

#[test]
fn ot_tests_pass_with_text_offset_in_bounded_time() {
    library_with_text_offset(OFFSET_LIBRARIES[2]);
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
    scheduled_programs_run_checked_as_plain_shard_0: 0,
    scheduled_programs_run_checked_as_plain_shard_1: 1,
    scheduled_programs_run_checked_as_plain_shard_2: 2,
    scheduled_programs_run_checked_as_plain_shard_3: 3,
    scheduled_programs_run_checked_as_plain_shard_4: 4,
    scheduled_programs_run_checked_as_plain_shard_5: 5,
    scheduled_programs_run_checked_as_plain_shard_6: 6,
    scheduled_programs_run_checked_as_plain_shard_7: 7,
    scheduled_programs_run_checked_as_plain_shard_8: 8,
    scheduled_programs_run_checked_as_plain_shard_9: 9,
    scheduled_programs_run_checked_as_plain_shard_10: 10,
    scheduled_programs_run_checked_as_plain_shard_11: 11,
);

shard_tests!(PROGRAMS_SHARD_TESTS, programs_shard;
    programs_run_checked_as_plain_shard_0: 0,
    programs_run_checked_as_plain_shard_1: 1,
    programs_run_checked_as_plain_shard_2: 2,
    programs_run_checked_as_plain_shard_3: 3,
    programs_run_checked_as_plain_shard_4: 4,
    programs_run_checked_as_plain_shard_5: 5,
    programs_run_checked_as_plain_shard_6: 6,
    programs_run_checked_as_plain_shard_7: 7,
    programs_run_checked_as_plain_shard_8: 8,
    programs_run_checked_as_plain_shard_9: 9,
    programs_run_checked_as_plain_shard_10: 10,
    programs_run_checked_as_plain_shard_11: 11,
    programs_run_checked_as_plain_shard_12: 12,
    programs_run_checked_as_plain_shard_13: 13,
    programs_run_checked_as_plain_shard_14: 14,
    programs_run_checked_as_plain_shard_15: 15,
    programs_run_checked_as_plain_shard_16: 16,
    programs_run_checked_as_plain_shard_17: 17,
    programs_run_checked_as_plain_shard_18: 18,
    programs_run_checked_as_plain_shard_19: 19,
    programs_run_checked_as_plain_shard_20: 20,
    programs_run_checked_as_plain_shard_21: 21,
    programs_run_checked_as_plain_shard_22: 22,
    programs_run_checked_as_plain_shard_23: 23,
    programs_run_checked_as_plain_shard_24: 24,
    programs_run_checked_as_plain_shard_25: 25,
    programs_run_checked_as_plain_shard_26: 26,
    programs_run_checked_as_plain_shard_27: 27,
    programs_run_checked_as_plain_shard_28: 28,
    programs_run_checked_as_plain_shard_29: 29,
    programs_run_checked_as_plain_shard_30: 30,
    programs_run_checked_as_plain_shard_31: 31,
    programs_run_checked_as_plain_shard_32: 32,
    programs_run_checked_as_plain_shard_33: 33,
    programs_run_checked_as_plain_shard_34: 34,
    programs_run_checked_as_plain_shard_35: 35,
    programs_run_checked_as_plain_shard_36: 36,
    programs_run_checked_as_plain_shard_37: 37,
    programs_run_checked_as_plain_shard_38: 38,
    programs_run_checked_as_plain_shard_39: 39,
    programs_run_checked_as_plain_shard_40: 40,
    programs_run_checked_as_plain_shard_41: 41,
    programs_run_checked_as_plain_shard_42: 42,
    programs_run_checked_as_plain_shard_43: 43,
    programs_run_checked_as_plain_shard_44: 44,
    programs_run_checked_as_plain_shard_45: 45,
    programs_run_checked_as_plain_shard_46: 46,
    programs_run_checked_as_plain_shard_47: 47,
    programs_run_checked_as_plain_shard_48: 48,
    programs_run_checked_as_plain_shard_49: 49,
    programs_run_checked_as_plain_shard_50: 50,
    programs_run_checked_as_plain_shard_51: 51,
    programs_run_checked_as_plain_shard_52: 52,
    programs_run_checked_as_plain_shard_53: 53,
    programs_run_checked_as_plain_shard_54: 54,
    programs_run_checked_as_plain_shard_55: 55,
    programs_run_checked_as_plain_shard_56: 56,
    programs_run_checked_as_plain_shard_57: 57,
    programs_run_checked_as_plain_shard_58: 58,
    programs_run_checked_as_plain_shard_59: 59,
    programs_run_checked_as_plain_shard_60: 60,
    programs_run_checked_as_plain_shard_61: 61,
    programs_run_checked_as_plain_shard_62: 62,
    programs_run_checked_as_plain_shard_63: 63,
    programs_run_checked_as_plain_shard_64: 64,
    programs_run_checked_as_plain_shard_65: 65,
    programs_run_checked_as_plain_shard_66: 66,
    programs_run_checked_as_plain_shard_67: 67,
    programs_run_checked_as_plain_shard_68: 68,
    programs_run_checked_as_plain_shard_69: 69,
    programs_run_checked_as_plain_shard_70: 70,
    programs_run_checked_as_plain_shard_71: 71,
);

/// The tests of each part take each of its programs once: one test for
/// each shard of `0..SCHEDULED_SHARDS` and `0..PROGRAMS_SHARDS`, none
/// empty, and those shards hold each program once.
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
}

/// `ALLOWED` names each program and part once, sorted by path, each in
/// the part that runs it, and each with an issue.
#[test]
fn the_allow_list_names_real_programs() {
    let pairs: Vec<(&str, bool)> =
        ALLOWED.iter().map(|(path, part, _)| (*path, *part == Part::Programs)).collect();
    let mut sorted = pairs.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(pairs, sorted, "ALLOWED: keep the lines sorted by path, each path and part once");
    let all = programs();
    for (path, part, issue) in ALLOWED {
        let runs = match part {
            Part::Scheduled => SCHEDULED.contains(path),
            Part::Programs => all.iter().any(|program| program == path),
        };
        assert!(runs, "ALLOWED: {path} is not one of part {part:?}'s programs");
        assert!(*issue > 0, "ALLOWED: {path} needs its issue");
    }
}

/// `without_live_count` leaves out the count of live blocks only as the
/// whole last line, and keeps anything else.
#[test]
fn the_live_count_is_left_out_only_as_the_last_line() {
    assert_eq!(without_live_count(b"heap: 0 blocks live\n"), b"");
    assert_eq!(without_live_count(b"done\nheap: -3 blocks live\n"), b"done\n");
    for kept in [
        &b"heap: 0 blocks live"[..],
        b"heap:  blocks live\n",
        b"heap: 1 blocks live\nmore\n",
        b"theheap: 1 blocks live\n",
        b"heap: 1a blocks live\n",
        b"",
    ] {
        assert_eq!(without_live_count(kept), kept);
    }
}

/// A checked build that isn't scheduled writes its count of live blocks
/// too (as tests/programs/argument-labels.lsc's does, `heap: 1 blocks
/// live`), and `difference` leaves it out there as for a scheduled one:
/// the count is the leak check's, not the shard's. Anything else it
/// writes still differs.
#[test]
fn an_unscheduled_build_s_live_count_is_left_out_too() {
    let output = |stderr: &[u8]| Output {
        status: std::process::ExitStatus::from_raw(0),
        stdout: b"ok\n".to_vec(),
        stderr: stderr.to_vec(),
    };
    let plain = output(b"");
    for words in [
        vec!["--checked-heap".to_string()],
        vec!["--scheduled".to_string(), "--checked-heap=widen:1".to_string()],
    ] {
        for count in [&b"heap: 0 blocks live\n"[..], b"heap: 1 blocks live\n"] {
            assert!(difference("a.lsc", &words, &plain, &Ok(output(count))).is_none(), "{words:?}");
        }
        assert!(difference("a.lsc", &words, &plain, &Ok(output(b"more\nheap: 1 blocks live\n"))).is_some());
    }
}

/// Part 3's `--text-offset` build has no checked heap, so `difference`
/// keeps a live-count-shaped last line and reads no report there: the
/// same bytes in both runs are the same, and an extra such line, or a
/// report-shaped one, is a difference the shard fails.
#[test]
fn an_offset_build_s_stderr_is_compared_as_it_is() {
    let output = |stderr: &[u8]| Output {
        status: std::process::ExitStatus::from_raw(0),
        stdout: b"ok\n".to_vec(),
        stderr: stderr.to_vec(),
    };
    let words = vec!["--text-offset".to_string()];
    for both in [&b"heap: 1 blocks live\n"[..], b"lsc: checked heap: a line the program prints\n"] {
        assert!(difference("a.lsc", &words, &output(both), &Ok(output(both))).is_none(), "{both:?}");
    }
    for extra in [&b"heap: 1 blocks live\n"[..], b"lsc: checked heap: x\n"] {
        let found =
            difference("a.lsc", &words, &output(b""), &Ok(output(extra))).expect("an extra line went unseen");
        assert!(found.excusable, "{extra:?}");
        assert!(found.text.contains("runs otherwise than its plain build"), "{}", found.text);
    }
    assert!(checks_heap(&["--checked-heap".to_string()]));
    assert!(checks_heap(&["--scheduled".to_string(), "--checked-heap=widen:1".to_string()]));
    assert!(!checks_heap(&words));
}

/// The shard fails a real stop: lists.lsc built with a planted double
/// release (`--plant-heap-bug release-twice`, as
/// tests/compiler_lsc2_checked_heap.rs builds it) against its plain build
/// gives a failure that starts with the checked heap's report, and one
/// that `ALLOWED` cannot excuse.
#[test]
fn a_planted_bug_fails_the_shard() {
    let source = "tests/compiler_lsc2_checked_heap/lists.lsc";
    let directory = scratch("planted");
    let plain_out = directory.join("lists.plain");
    let built = build(&[], source, &plain_out).unwrap();
    assert!(built.status.success(), "{source}: {}\n{}", built.status, lossy(&built.stderr));
    let plain = run(&plain_out).unwrap();
    assert!(plain.status.success(), "{source}, plain: {}\n{}", plain.status, lossy(&plain.stderr));
    let words = ["--checked-heap", "--plant-heap-bug", "release-twice"].map(str::to_string);
    let out = directory.join("lists.planted");
    let built = build(&words, source, &out).unwrap();
    assert!(built.status.success(), "{source}, planted: {}\n{}", built.status, lossy(&built.stderr));
    let found = difference(source, &words, &plain, &run(&out)).expect("the planted bug went unseen");
    assert!(!found.excusable, "ALLOWED could excuse the planted bug:\n{}", found.text);
    let head = format!(
        "{source} built with `{}`: the checked heap stopped it: {REPORT}release of a freed block",
        words.join(" ")
    );
    assert!(found.text.starts_with(&head), "not a stop by the checked heap:\n{}", found.text);
    let mut failures = Vec::new();
    settle(Some(1), source, vec![found], &mut failures);
    assert_eq!(failures.len(), 1, "an allowed program's stop by the checked heap must fail");
}
