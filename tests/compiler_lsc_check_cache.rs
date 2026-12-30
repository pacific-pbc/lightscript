//! lsc's check cache (compiler/lsc/check_cache.lsc;
//! the per-module reuse design):
//! an edit build of a program of modules checks the edited module's
//! function bodies and replays every other module's check from the build
//! before it.
//!
//! Each build here is made three ways, each with a cache of its own: with
//! the check cache, with `LSC_CHECK_CACHE=verify`, which also checks every
//! function and fails the build where a replayed check differs, and with
//! `LSC_BUILD_CACHE=off`. The three give the same executable, byte for
//! byte, and print the same warnings and errors; the log of the first
//! (`LSC_BUILD_CACHE_LOG=1`) says which modules' checks it replayed.
//!
//! 1. An edit inside a function's body misses only its own module, and
//!    leaves D, the digest of what every module's check starts from, as
//!    it was, even where it moves the ids of the functions after it.
//! 2. An edit that another module's check reads misses that module too: a
//!    callee's parameter type, `:` for `fits`, a field default.
//! 3. A module whose check warns only after the body loop (a held
//!    capability never used, a `?:` never null, a naming warning in a
//!    body, a `gpu` function's plain `int`) is kept, and a build that
//!    replays it prints the same warnings; an edit that removes a warning,
//!    in the module or in one it reads, is seen. A run whose body loop
//!    writes a warning on its own module's lines is kept (`csKeepable`),
//!    prints the same warning when replayed, and is checked again when a
//!    free function is added anywhere (`checkNamesGuard`).
//! 4. A program with an error reports it as a build without the cache.
//! 5. A damaged entry is a miss, never an error or another executable.
//! 6. `LSC_CHECK_CACHE=off` and `=verify` keep the executables out of the
//!    build cache, and `=off` keeps no check.
//! 7. A field added to the checker's state, or removed, fails a test until
//!    the check cache handles it.
//! 8. A build with other stamps checks every module again, so `build.get`
//!    gives the new value.
//! 9. A replayed module's struct tests, narrowings, changes in place and
//!    dispatches through a type parameter are still checked against each
//!    call, so a new call that one refuses fails.
//! 10. `lsc check` keeps each module's check too, checked five ways
//!     (`check_step`): with the check cache, under `verify`, with the
//!     build cache off, and twice with a cache and no log, which must
//!     print exactly what the check without the cache prints. A check with no
//!     edit replays every module, and an edit in a body checks only its
//!     module again.
//! 11. A check and a build of the same program replay each other's kept
//!     checks; a library check, a dev check, a node check and a stamped check
//!     each key their own.
//! 12. A check that warns or fails prints what it prints without the
//!     cache, keeps the check of a module that warns only after the body
//!     loop, and keeps a run whose body loop warns on its own module's lines.
//! 13. An edit to a callee's optional capabilities reaches each caller's
//!     kept mask and checks.
//! 14. With jobs, a statement above a closure in an earlier module, one
//!     that binds a local and one that does not, above an unannotated
//!     closure and above a block call, and a closure added in a body,
//!     keep the later module's check: its job is kept without D's chain
//!     too and merged again where the chained key misses. A check without jobs merges the jobs one
//!     with jobs kept, but keeps none: in a cache only checks without
//!     jobs wrote, the later module is checked again, as before.
//! 15. A kept job whose merge is refused (here a wrong guess of a started
//!     task, once an earlier module starts one) is removed, and its run
//!     checked again: without jobs serially, with jobs through the
//!     workers' job; each is kept under D's chain, which the next check
//!     hits.
//! 16. The content digests reused between builds (check_digest_reuse.lsc):
//!     every group's but an edited one's, and none of an untouched module's once
//!     another module's edit makes its link write into it.
//! 17. The json codecs' check is a unit of its own:
//!     kept and replayed where an edit leaves them, wherever their start
//!     moves; checked again where a codec changes; the spread helpers stay
//!     in the one unkept run of the functions past the modules; and
//!     `LSC_CHECK_CODEC_UNIT=off` puts the codecs back in it.
//! 18. A build leaves the check's start for its front end to free (`check
//!     start: kept for the front end`); a build with
//!     `LSC_FREE_OFF_PATH=off` and `lsc check` free it where they did
//!     (`freed here`).

#[path = "support/base64.rs"]
mod base64;
#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/docstrings.rs"]
mod docstrings;
#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

/// The CPU workers each lsc run here has (`LSC_CPU_WORKERS`): 16, as
/// the check-jobs tests' `CHECK_CPU_WORKERS` gives its runs.
/// Unset, lsc takes a worker per CPU and its CPU time grows with the host
/// (164.5 s against 78.9 s at 16 on a 256-CPU host for one check, Nov 20
/// 2026), and these runs have no CPU limit to stop it.
const CHECK_CPU_WORKERS: &str = "16";

/// An lsc command with its CPU workers pinned (`CHECK_CPU_WORKERS`): every
/// lsc run in this file starts from it, so none takes the test process's
/// count, which is unset under our CI and 2 under a host reservation.
/// Its timings log is off (`LSC_TIMINGS_LOG=off`), whatever the test
/// process has: .cargo/config.toml turns it off only under cargo, and our
/// CI's runner of a test binary names its own account's log, so a test
/// binary run on its own or by that runner wrote the forced closure
/// mismatches here to the host's log, which the fleet's nightly counts
/// (alert 3a0404ff, Dec 10 2026: 24 false rows). A test that reads a record sets its own path
/// after (`cutoff_command`, `check_with_env`'s callers).
fn lsc_command() -> Command {
    let mut command = Command::new(lsc_bound());
    command.env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS);
    command.env("LSC_TIMINGS_LOG", "off");
    // Kill switches that keep a build's executables out of the build
    // cache, so a runner with one set still gets the hits these tests
    // assert; a test that wants one sets it after.
    command
        .env_remove("LSC_CHECK_MERGE_DECODE")
        .env_remove("LSC_CHECK_CLOSURE_SAMPLE")
        .env_remove("LSC_CHECK_PLACE_TYPES");
    command
}

/// Every lsc run here starts with its timings log off (`lsc_command`), so a
/// test that forces a mismatch writes no record to the host's log however
/// the test binary is run: by cargo, by pr-run or on its own.
#[test]
fn every_lsc_run_here_starts_with_its_timings_log_off() {
    let command = lsc_command();
    let timings =
        command.get_envs().find(|(name, _)| *name == "LSC_TIMINGS_LOG").and_then(|(_, value)| value);
    assert_eq!(timings, Some(std::ffi::OsStr::new("off")), "lsc_command's LSC_TIMINGS_LOG");
}

/// The timings logs (`timings.jsonl` or a rotated one) under `dirs`, at
/// any depth: a forced mismatch run given a home and state folder of the
/// test's own must leave none there, as it would in the host's.
fn timings_logs_under(dirs: &[&Path]) -> Vec<PathBuf> {
    let mut logged = Vec::new();
    let mut stack: Vec<PathBuf> = dirs.iter().map(|dir| dir.to_path_buf()).collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let named = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("timings"));
            if path.is_dir() {
                stack.push(path);
            } else if named {
                logged.push(path);
            }
        }
    }
    logged
}

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-check-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended, tried again while the lsc
/// that another test thread has just written is busy (ETXTBSY), as
/// tests/compiler_lsc_build_cache.rs does.
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// A program of three modules: `a` declares what `b` uses, and main.lsc
/// calls both.
const A: &str = "pub interface Named:
  fn name(self) -> str

pub struct Dog impl Named:
  tag: str

  fn name(self) -> str:
    \"dog \" + self.tag

pub struct Point:
  x: int in 0..100
  y: int = 3

pub fn scale(n: int in 0..100) -> int in 0..200:
  n * 2

pub fn label<T: Named>(v: T) -> str:
  v.name()
";

const B: &str = "import a

pub fn greeting() -> str:
  \"hello\"

pub fn doubled() -> int:
  a.scale(21)

pub fn point() -> int:
  p = a.Point(x: 1)
  p.y

pub fn named() -> str:
  a.label(a.Dog(tag: \"rex\"))

pub fn xs() -> int:
  points = [a.Point(x: 4), a.Point(x: 5)]
  got = points.map(.x)
  got.get(1) ?: 0

pub fn later() -> str:
  \"later\"
";

const MAIN: &str = "import a
import b

fn shown() -> str:
  \"shown\"

fn main[log]():
  log(b.greeting())
  log(b.doubled())
  log(b.point())
  log(b.named())
  log(b.later())
  log(b.xs())
  log(a.scale(1))
  log(shown())
";

fn program(directory: &Path) {
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::create_dir_all(directory.join("b")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), A).unwrap();
    std::fs::write(directory.join("b/b.lsc"), B).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
}

/// `file` in `directory` with `from` replaced by `to`, which must be there.
fn edit(directory: &Path, file: &str, from: &str, to: &str) {
    let path = directory.join(file);
    let was = std::fs::read_to_string(&path).unwrap();
    assert!(was.contains(from), "{file} has no {from:?}");
    std::fs::write(&path, was.replacen(from, to, 1)).unwrap();
}

/// One way to build: its name, its cache's directory, and its switches,
/// with `extra` after `build`. A way `<switches>@<cache>`, as
/// "serial@kept", builds with that way's switches in the cache of the
/// way after the `@`.
fn build_with(directory: &Path, way: &str, extra: &[&str]) -> Output {
    build_at(directory, way, extra, "main.lsc")
}

/// `build_with`, of `source` in place of main.lsc.
fn build_at(directory: &Path, way: &str, extra: &[&str], source: &str) -> Output {
    let (switches, cache) = way.split_once('@').unwrap_or((way, way));
    // Each way's program in a folder of its own, under one file name: a
    // macOS program's signature names its file, as Apple's linker's does.
    std::fs::create_dir_all(directory.join(format!("out-{way}"))).unwrap();
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join(format!("cache-{cache}")))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LINK_CODECS")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_DECL_KEYS")
        .env_remove("LSC_CHECK_FILE_GROUPS")
        .env_remove("LSC_CHECK_CODEC_UNIT")
        .env_remove("LSC_CHECK_RUN_MAX")
        .env_remove("LSC_TEST_CHECK_GROUP_FLOOR")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_CHECK_DIGEST_REUSE")
        .env_remove("LSC_CHECK_REPLAY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env_remove("LSC_CHECK_REUSE_REASONS")
        // Pinned (`CHECK_CPU_WORKERS`), so the jobs run on real threads
        // whatever the host: under a host reservation the test
        // process holds two (tests/support/pick_jobs.rs).
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_LOWER_TAINTED_KEYS")
        .env_remove("LSC_FREE_OFF_PATH")
        .arg("build")
        .args(extra)
        .args([source, "-o", &format!("out-{way}/out")]);
    match switches {
        "verify" => {
            command.env("LSC_CHECK_CACHE", "verify");
        }
        // Relocation switched off.
        "norelocate" => {
            command.env("LSC_CHECK_RELOCATE", "off");
        }
        // lsc's own default, the switch unset.
        "default" => {
            command.env_remove("LSC_CHECK_RELOCATE");
        }
        // b's kept job refused before its merge, with jobs.
        "refuse-b" => {
            command.env("LSC_TEST_CHECK_VERIFY", "refuse:b").env("LSC_CHECK_JOBS", "4");
        }
        // The body loop's runs checked as jobs and merged, under `verify`, which compares the whole state after the
        // loop with a loop that checks every function.
        "jobs" => {
            command.env("LSC_CHECK_CACHE", "verify").env("LSC_CHECK_JOBS", "4");
        }
        // With jobs, whatever the machine's CPUs, which a check below
        // `checkJobsDefaultFloor()` workers runs without: its runs kept as
        // jobs, without D's chain.
        "kept" => {
            command.env("LSC_CHECK_JOBS", "4");
        }
        // `kept` / `jobs` / `acrossoff` with `LSC_MODULE_KEYS=off`, for tests
        // whose premise requires `body_waits` and `wait_sites` in `D(first)`.
        "kept-mkoff" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_MODULE_KEYS", "off");
        }
        "jobs-mkoff" => {
            command.env("LSC_CHECK_CACHE", "verify").env("LSC_CHECK_JOBS", "4").env("LSC_MODULE_KEYS", "off");
        }
        "acrossoff-mkoff" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_CHECK_ACROSS", "off").env("LSC_MODULE_KEYS", "off");
        }
        // `kept` under the module keys (`LSC_MODULE_KEYS=on`).
        "keyson" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_MODULE_KEYS", "on");
        }
        // Without jobs: every miss checked serially and kept under D's
        // chain; where a chained key misses, the kept job a build with
        // jobs kept merged.
        "serial" => {
            command.env("LSC_CHECK_JOBS", "1");
        }
        // `kept` with kept jobs keyed on the whole D(first), the kill switch
        // of their merges across programs.
        "acrossoff" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_CHECK_ACROSS", "off");
        }
        // `kept` with the rest lists reused and each group's and module's
        // reason for its reuse logged (check_reuse_reasons.lsc).
        "reasons" => {
            command
                .env("LSC_CHECK_JOBS", "4")
                .env("LSC_REST_REUSE", "on")
                .env("LSC_CHECK_REUSE_REASONS", "items");
        }
        // `reasons` with the counts alone (`count`), no item lines.
        "reasonscount" => {
            command
                .env("LSC_CHECK_JOBS", "4")
                .env("LSC_REST_REUSE", "on")
                .env("LSC_CHECK_REUSE_REASONS", "count");
        }
        // `reasons` with the reasons log off, as unset.
        "reasonsoff" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_REST_REUSE", "on");
        }
        // Without jobs, under `verify`, which builds no executable from the
        // cache, so a build of sources a build before kept checks again.
        "serialv" => {
            command.env("LSC_CHECK_JOBS", "1").env("LSC_CHECK_CACHE", "verify");
        }
        "off" => {
            command.env("LSC_BUILD_CACHE", "off");
        }
        // The check cache on, and the check end's kept facts
        // (check_stops.lsc) made again and compared with each one read back.
        "endverify" => {
            command.env("LSC_CHECK_END_KEPT", "verify");
        }
        // The kill switch of freeing the build's dying values off its
        // critical path (compiler/lsc/drop_later.lsc).
        "freeoff" => {
            command.env("LSC_FREE_OFF_PATH", "off");
        }
        // The check digest reuse's kept parts read back as zeros and every
        // reused group worked out again (check_digest_reuse.lsc): under
        // `on`, and under its `verify`.
        "tamper" => {
            command.env("LSC_TEST_CHECK_VERIFY", "digest-tamper");
        }
        "tamperv" => {
            command.env("LSC_TEST_CHECK_VERIFY", "digest-tamper").env("LSC_CHECK_DIGEST_REUSE", "verify");
        }
        // `kept` (kept jobs, so `checkKeptAhead` reads them) in a cache kept
        // to 1 byte: each store's prune keeps only what the build used
        // (cache.lsc, `cachePruneDue`'s "a small `max`").
        "keptprune" => {
            command.env("LSC_CHECK_JOBS", "4").env("LSC_BUILD_CACHE_MAX_BYTES", "1");
        }
        // The replay's largest tables applied in tasks at each barrier, and
        // also one after another and compared.
        "replayverify" => {
            command.env("LSC_CHECK_REPLAY", "verify");
        }
        // The replay's kill switch: every table applied at its run.
        "replayserial" => {
            command.env("LSC_CHECK_REPLAY", "serial");
        }
        // `replayverify` with the tasks' tables made to differ from the
        // serial apply's: the check fails.
        "replayskew" => {
            command.env("LSC_CHECK_REPLAY", "verify").env("LSC_TEST_CHECK_VERIFY", "replay-skew");
        }
        // A deferred table read back bad at the barrier: every run checked
        // again and kept anew.
        "replaybad" => {
            command.env("LSC_TEST_CHECK_VERIFY", "replay-bad");
        }
        // Each kept entry's ranges table written with a byte no read takes,
        // its length right: a plain hit jumps it, and
        // the barrier finds it bad.
        // Relocation off and the cutoff keying without a sample, so every
        // hit after a miss is a plain one and defers.
        "sizedbad" => {
            command
                .env("LSC_TEST_CHECK_VERIFY", "sized-bad")
                .env("LSC_CHECK_RELOCATE", "off")
                .env("LSC_CHECK_CUTOFF", "keys");
        }
        "plainhits" => {
            command.env("LSC_CHECK_RELOCATE", "off").env("LSC_CHECK_CUTOFF", "keys");
        }
        "plainserial" => {
            command
                .env("LSC_CHECK_RELOCATE", "off")
                .env("LSC_CHECK_CUTOFF", "keys")
                .env("LSC_CHECK_REPLAY", "serial");
        }
        "declkeysoff" => {
            command.env("LSC_CHECK_DECL_KEYS", "off");
        }
        // File groups with a
        // floor of one function (`checkGroupFloor`), so a module of a few
        // files is cut at each; under `verify`; and with groups off, the
        // kill switch.
        "groups" => {
            command.env("LSC_TEST_CHECK_GROUP_FLOOR", "1");
        }
        "groupsv" => {
            command.env("LSC_TEST_CHECK_GROUP_FLOOR", "1").env("LSC_CHECK_CACHE", "verify");
        }
        "groupsoff" => {
            command.env("LSC_TEST_CHECK_GROUP_FLOOR", "1").env("LSC_CHECK_FILE_GROUPS", "off");
        }
        // The codec unit under `verify`, with the module keys pinned off
        // (`LSC_MODULE_KEYS`, under which the unit stands aside), whatever
        // their default where the test runs; its kill switch, likewise;
        // and the module keys under `verify`, where the unit stands aside.
        "codecv" => {
            command.env("LSC_CHECK_CACHE", "verify").env("LSC_MODULE_KEYS", "off");
        }
        "codecoff" => {
            command
                .env("LSC_CHECK_CODEC_UNIT", "off")
                .env("LSC_CHECK_CACHE", "verify")
                .env("LSC_MODULE_KEYS", "off");
        }
        "codecmk" => {
            command.env("LSC_CHECK_CACHE", "verify").env("LSC_MODULE_KEYS", "verify");
        }
        "codecmkon" => {
            command.env("LSC_CHECK_CACHE", "verify").env("LSC_MODULE_KEYS", "on");
        }
        // The codec unit under `verify` with the module keys as lsc's own
        // default leaves them: the tripwire of the codec unit's stand-aside
        // (`the_codec_unit_is_on_under_the_default_module_keys`).
        "codecdefault" => {
            command.env("LSC_CHECK_CACHE", "verify").env_remove("LSC_MODULE_KEYS");
        }
        _ => {}
    }
    output_of(&mut command)
}

/// What a build printed itself: its standard error without the caches'
/// log lines.
fn printed(output: &Output) -> String {
    let err = text(&output.stderr);
    err.lines().filter(|line| !line.starts_with("lsc build: ")).collect::<Vec<_>>().join("\n")
}

/// The modules a build's log names after `check <word> `.
fn logged(output: &Output, word: &str) -> Vec<String> {
    let prefix = format!("lsc build: check {word} ");
    let mut out: Vec<String> = text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| rest.split(':').next().unwrap().to_string())
        .collect();
    out.sort();
    out
}

/// What lsc's output scrub (lib/scrub, `inDigest`) writes in place of a run
/// of 13 to 16 digits that passes Luhn with a card issuer's prefix, in a hex
/// word shorter than 32 characters: a closure line's digest of 16 hex digits,
/// and the digest and parts of the D(first) line that are under 32, are such
/// words, and so can print this.
const SCRUBBED_CARD: &str = "(secret: card)";

/// `line` with each scrubbed run (`SCRUBBED_CARD`, which holds a space) as
/// one word, `<card>`, so a parser that splits on spaces or reads a part up
/// to the next space finds the words it counts on. A scrubbed digest is
/// then one word like `adc<card>` that equals the same digest's; two
/// digests that differ only inside their scrubbed runs read the same.
fn one_word_per_digest(line: &str) -> String {
    line.replace(SCRUBBED_CARD, "<card>")
}

/// The line that gives D(first) (`check D <digest>: <parts>`), with a
/// scrubbed digest or part as one word (`one_word_per_digest`).
fn first_digest(output: &Output) -> String {
    let err = text(&output.stderr);
    let line = err.lines().find(|line| line.starts_with("lsc build: check D "));
    one_word_per_digest(line.unwrap_or_else(|| panic!("no D line: {err}")))
}

/// The digest word of a D(first) line (`first_digest`).
fn d_word(line: &str) -> String {
    line.split_whitespace().nth(4).unwrap_or("").to_string()
}

/// The typer's part of a D(first) line (`first_digest`).
fn typer_word(line: &str) -> String {
    line.split("typer ").nth(1).unwrap_or("").split(' ').next().unwrap_or("").to_string()
}

#[test]
fn a_d_line_with_a_scrubbed_digest_or_part_still_parses() {
    let plain = "lsc build: check D 0123456789abcdef: typer 0123456789abcdef0123456a; 5 nodes past the slots";
    let scrubbed = "lsc build: check D adc(secret: card): typer 0123(secret: card)45; 5 nodes past the slots";
    assert_eq!(d_word(&one_word_per_digest(plain)), "0123456789abcdef:");
    assert_eq!(d_word(&one_word_per_digest(scrubbed)), "adc<card>:");
    assert_eq!(typer_word(&one_word_per_digest(plain)), "0123456789abcdef0123456a;");
    assert_eq!(typer_word(&one_word_per_digest(scrubbed)), "0123<card>45;");
    // A scrubbed digest equals itself and not another digest.
    assert_eq!(d_word(&one_word_per_digest(scrubbed)), d_word(&one_word_per_digest(scrubbed)));
    assert_ne!(d_word(&one_word_per_digest(scrubbed)), d_word(&one_word_per_digest(plain)));
}

/// What a build with the check cache did, once the build with `verify`
/// and the one without any cache agreed with it.
struct Step {
    on: Output,
    // The build under `verify`.
    verify: Output,
    hits: Vec<String>,
    misses: Vec<String>,
}

/// The program in `directory` built the three ways: they must end alike,
/// print alike, and, where they pass, give the same bytes.
fn step(directory: &Path) -> Step {
    step_with(directory, &[])
}

/// `step`, with `extra` after `build`.
fn step_with(directory: &Path, extra: &[&str]) -> Step {
    step_ways(directory, "on", "verify", extra)
}

/// `step`, with the build `on_way` and the one `verify_way` in place of
/// "on" and "verify".
fn step_ways(directory: &Path, on_way: &str, verify_way: &str, extra: &[&str]) -> Step {
    let on = build_with(directory, on_way, extra);
    let verify = build_with(directory, verify_way, extra);
    let off = build_with(directory, "off", extra);
    let shown = |o: &Output| format!("{:?}\n{}", o.status.code(), text(&o.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}\noff: {}", shown(&on), shown(&off));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}\noff: {}", shown(&verify), shown(&off));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
    assert_eq!(printed(&verify), printed(&off), "verify and off printed otherwise");
    if off.status.success() {
        let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
        assert!(bytes(on_way) == bytes("off"), "the check cache gave other bytes: {}", shown(&on));
        assert!(bytes(verify_way) == bytes("off"), "verify gave other bytes");
    }
    let hits = logged(&on, "hit");
    let misses = logged(&on, "miss");
    Step { on, verify, hits, misses }
}

fn names(list: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    out.sort();
    out
}

#[test]
fn an_edit_in_a_body_checks_only_its_module() {
    let directory = scratch("bodies");
    program(&directory);
    let cold = step(&directory);
    assert!(cold.hits.is_empty(), "a cold build replayed {:?}", cold.hits);
    for module in ["a", "b"] {
        assert!(cold.misses.contains(&module.to_string()), "{module} not checked: {:?}", cold.misses);
    }
    let d = first_digest(&cold.on);
    let all = cold.misses.clone();
    // A string changed.
    edit(&directory, "b/b.lsc", "\"later\"", "\"later on\"");
    let string = step(&directory);
    assert_eq!(string.misses, names(&["b"]));
    let others: Vec<String> = all.iter().filter(|m| *m != "b").cloned().collect();
    assert_eq!(string.hits, others);
    assert_eq!(first_digest(&string.on), d);
    // A statement added in a later function.
    edit(&directory, "b/b.lsc", "pub fn later() -> str:\n", "pub fn later() -> str:\n  word = \"on\"\n");
    edit(&directory, "b/b.lsc", "\"later on\"", "\"later \" + word");
    let statement = step(&directory);
    assert_eq!(statement.misses, names(&["b"]));
    assert_eq!(statement.hits, others);
    // A statement added in b's first function, which moves the ids of
    // every function after it in b, but no other module's, and not D.
    edit(&directory, "b/b.lsc", "  \"hello\"\n", "  first = \"hel\"\n  first + \"lo\"\n");
    let moved = step(&directory);
    assert_eq!(moved.misses, names(&["b"]));
    assert_eq!(moved.hits, others);
    assert_eq!(first_digest(&moved.on), d, "an edit in a body moved D");
    // An edit in main.lsc's own function.
    edit(&directory, "main.lsc", "\"shown\"", "\"shown!\"");
    let root = step(&directory);
    assert!(root.misses.iter().all(|m| m != "a" && m != "b"), "{:?}", root.misses);
    assert!(root.hits.contains(&"a".to_string()) && root.hits.contains(&"b".to_string()), "{:?}", root.hits);
}

/// A first module whose functions hold closures, an unannotated one and a
/// block call's, each in a function of its own, and a later module that
/// calls them; the root imports the first before the later one, so it is
/// checked first.
const EARLY_CLOSURES: &str = "pub fn labels(xs: List<str>) -> List<str>:
  xs.map(s => \"PR: \" + s)

pub fn walk(xs: List<int>) -> int:
  xs.each(): _ => pass
  xs.length()

pub fn spare() -> int:
  1
";

const LATE_CLOSURES: &str = "import early

pub fn later() -> str:
  n = early.labels([\"a\"]).length()
  m = early.walk([1, 2])
  f'later ${n} ${m}'

pub fn last() -> str:
  \"last\"
";

const MAIN_CLOSURES: &str = "import early
import late

fn main[log]():
  log(early.spare())
  log(late.later())
  log(late.last())
";

/// A statement above a
/// closure in its own function moves the closure's definition, its
/// literal's place and, where it binds a local, its captured scope, which
/// the earlier module's cross digest holds, and so D's chain. With jobs,
/// the later module's run is kept as its job, without the chain, too,
/// and merged again where the chained key misses: D(first) does not move,
/// and the build gives the same bytes as one without the cache
/// (`kept_step`, under `verify` too). A check without jobs
/// (`LSC_CHECK_JOBS=1`) replays the chained entries a build with jobs kept
/// ("serialv@kept") and merges its kept jobs where they miss
/// ("serial@held"); in a cache that only checks without jobs wrote
/// ("serial"), the later module is checked again, as before.
#[test]
fn a_statement_above_a_closure_keeps_the_later_modules() {
    let directory = scratch("closures");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_CLOSURES).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_CLOSURES).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_CLOSURES).unwrap();
    let kept_step = |directory: &Path| step_ways(directory, "kept", "jobs", &[]);
    let cold = kept_step(&directory);
    assert!(cold.on.status.success(), "the program failed: {}", text(&cold.on.stderr));
    for module in ["early", "late"] {
        assert!(cold.misses.contains(&module.to_string()), "{module} not checked: {:?}", cold.misses);
    }
    let serial_cold = build_with(&directory, "serial", &[]);
    assert!(serial_cold.status.success(), "{}", text(&serial_cold.stderr));
    // A third cache whose runs are kept as jobs, which only the checks
    // without jobs below read: each edit moves D's chain past the chained
    // entry the one before kept, so they merge the cold build's kept jobs.
    let held_cold = build_with(&directory, "kept@held", &[]);
    assert!(held_cold.status.success(), "{}", text(&held_cold.stderr));
    let d = first_digest(&cold.on);
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    // Without jobs, in the cache the build with jobs kept: every run
    // replays its chained entry, so nothing is checked again.
    let replayed = build_with(&directory, "serialv@kept", &[]);
    assert!(replayed.status.success(), "{}", text(&replayed.stderr));
    assert!(logged(&replayed, "miss").is_empty(), "without jobs: {}", text(&replayed.stderr));
    assert!(
        text(&replayed.stderr).lines().any(|line| line == "lsc build: check hit late"),
        "without jobs, late not replayed: {}",
        text(&replayed.stderr)
    );
    assert!(bytes("serialv@kept") == bytes("off"), "without jobs, other bytes");
    let edits = [
        (
            "a local bound above an unannotated closure that captures it",
            "  xs.map(s => \"PR: \" + s)\n",
            "  prefix = \"PR\"\n  xs.map(s => prefix + \": \" + s)\n",
        ),
        (
            "a statement above a block call",
            "  xs.each(): _ => pass\n",
            "  if xs.length() > 9: pass\n  xs.each(): _ => pass\n",
        ),
        (
            "a closure added",
            "pub fn spare() -> int:\n  1\n",
            "pub fn spare() -> int:\n  got = [1, 2].map(n => n.text())\n  got.length()\n",
        ),
    ];
    let mut merged_once = false;
    for (what, from, to) in edits {
        edit(&directory, "early/early.lsc", from, to);
        let kept = kept_step(&directory);
        assert!(kept.on.status.success(), "{what}: {}", text(&kept.on.stderr));
        assert_eq!(kept.misses, names(&["early"]), "{what}: {}", text(&kept.on.stderr));
        assert!(kept.hits.contains(&"late".to_string()), "{what}: {:?}", kept.hits);
        assert!(
            text(&kept.on.stderr).contains("lsc build: check hit late: its kept job merged"),
            "{what}: late's kept job did not merge: {}",
            text(&kept.on.stderr)
        );
        assert_eq!(first_digest(&kept.on), d, "{what}: moved D");
        let serial = build_with(&directory, "serial", &[]);
        assert!(serial.status.success(), "{what}: {}", text(&serial.stderr));
        // Under declaration keys the chain leaves out the type-walk caches,
        // so an edit that changes no other cross fact of early's keeps
        // late's chained key: late is kept, and there is no miss to merge.
        if logged(&serial, "hit").contains(&"late".to_string()) {
            assert!(bytes("serial") == bytes("off"), "{what}: without jobs, other bytes");
            continue;
        }
        assert!(
            logged(&serial, "miss").contains(&"late".to_string()),
            "{what}: without jobs, late was neither kept nor checked: {}",
            text(&serial.stderr)
        );
        // Without jobs, where the chained key misses: late's kept job
        // merges there too.
        let merged = build_with(&directory, "serial@held", &[]);
        assert!(merged.status.success(), "{what}: {}", text(&merged.stderr));
        assert!(
            text(&merged.stderr).contains("lsc build: check hit late: its kept job merged"),
            "{what}: without jobs, late's kept job did not merge: {}",
            text(&merged.stderr)
        );
        assert!(bytes("serial@held") == bytes("off"), "{what}: without jobs, other bytes");
        merged_once = true;
    }
    assert!(merged_once, "no edit moved late's chained key, so no kept job merged without jobs");
}

/// A root that waits on the later module's last function, which starts a
/// task, and starts none itself until the test's edit. That function is
/// the loop's last, which is checked on its own, so no run before
/// `later`'s starts a task, and its job's guess (none started) holds.
const EARLY_REFUSED: &str = "pub fn fib(n: int in 0..40) -> int:
  if n < 2: return n
  fib(n - 1).add(fib(n - 2), saturate)

pub fn go(n: int in 0..40) -> int:
  fib(n)
";

const LATE_REFUSED: &str = "import early

pub fn later() -> str:
  x = early.fib(5)
  f'later ${x}'

pub fn spare[task](n: int in 0..40) -> int:
  h = task early.fib(n)
  v <= h
  v
";

const MAIN_REFUSED: &str = "import early
import late

fn main[log, task]():
  log(early.go(6))
  log(late.later())
  n <= late.spare(2)
  log(n)
";

/// The lines of a build's log that name a refused kept job of `module`.
fn refusals(output: &Output, module: &str) -> Vec<String> {
    let prefix = format!("lsc build: check kept job of {module} refused: ");
    text(&output.stderr).lines().filter(|line| line.starts_with(&prefix)).map(str::to_string).collect()
}

/// A kept job whose merge is refused is removed, and its run is checked
/// again. The first build with jobs keeps every run as a job, the later
/// module's with its guess that no task had started. The edit has the
/// root, checked first, start a task in a body that already waited,
/// which leaves D(first) as it was and moves D's chain, so the later
/// module's chained key misses and its kept job is read and refused (a
/// wrong guess of a started task, the merge's one refusal a valid program
/// reaches). Without jobs, the run is checked serially; with jobs,
/// through the workers' job of it, whose guess is this build's. Each is
/// kept under D's chain, which the next check replays, with no refusal;
/// and after a second edit that moves D's chain again, the run misses
/// with no refusal: the refused job is gone. Each build gives a cache-off
/// build's bytes. The checks after a refusal build under `verify`, which
/// builds no executable from the cache, so they check again.
#[test]
fn a_refused_kept_job_is_removed_and_checked_again() {
    let directory = scratch("refused-job");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_REFUSED).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_REFUSED).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_REFUSED).unwrap();
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    // Two caches, each with every run kept as a job: "kept" for the checks
    // without jobs below, "kept@pool" for those with.
    let cold = step_ways(&directory, "kept", "jobs", &[]);
    assert!(cold.on.status.success(), "the program failed: {}", text(&cold.on.stderr));
    let pool_cold = build_with(&directory, "kept@pool", &[]);
    assert!(pool_cold.status.success(), "{}", text(&pool_cold.stderr));
    let d = first_digest(&cold.on);
    let spare = "  n <= late.spare(2)\n";
    // The edits write `log.info`, not a bare `log`: the linker gives each
    // bare `log(x)` its `log.info` receiver as a node past the slots
    // (`Linker.expr`), which the D line counts, so adding one would move
    // the line's count though not D.
    edit(
        &directory,
        "main.lsc",
        spare,
        "  h = task early.fib(3)\n  m <= h\n  log.info(m)\n  n <= late.spare(2)\n",
    );
    let off = build_with(&directory, "off", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    let refused = |output: &Output| {
        let lines = refusals(output, "late");
        assert_eq!(lines.len(), 1, "late's kept job not refused once: {}", text(&output.stderr));
    };
    // Without jobs: refused, removed, checked serially.
    let serial = build_with(&directory, "serial@kept", &[]);
    assert!(serial.status.success(), "{}", text(&serial.stderr));
    assert_eq!(first_digest(&serial), d, "the edit moved D(first)");
    refused(&serial);
    assert!(logged(&serial, "miss").contains(&"late".to_string()), "{}", text(&serial.stderr));
    assert!(bytes("serial@kept") == bytes("off"), "without jobs, other bytes after the refusal");
    // The next check without jobs: the kept job is gone, and the chained
    // entry the refusal's check kept hits.
    let again = build_with(&directory, "serialv@kept", &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(refusals(&again, "late").is_empty(), "refused again: {}", text(&again.stderr));
    assert!(
        text(&again.stderr).lines().any(|line| line == "lsc build: check hit late"),
        "late not replayed under D's chain: {}",
        text(&again.stderr)
    );
    assert!(logged(&again, "miss").is_empty(), "{}", text(&again.stderr));
    assert!(bytes("serialv@kept") == bytes("off"), "without jobs, other bytes after the replay");
    // The refused job's file is gone: a closure added to the root moves
    // D's chain again, so late's chained key misses where its kept job,
    // had it stayed, would be read and refused alike.
    edit(
        &directory,
        "main.lsc",
        spare,
        "  log.info([1, 2].map(k => k.text()).length())\n  n <= late.spare(2)\n",
    );
    let off = build_with(&directory, "off", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    let gone = build_with(&directory, "serialv@kept", &[]);
    assert!(gone.status.success(), "{}", text(&gone.stderr));
    assert_eq!(first_digest(&gone), d, "the second edit moved D(first)");
    assert!(refusals(&gone, "late").is_empty(), "the refused job was kept: {}", text(&gone.stderr));
    assert!(logged(&gone, "miss").contains(&"late".to_string()), "{}", text(&gone.stderr));
    assert!(bytes("serialv@kept") == bytes("off"), "without jobs, other bytes after the second edit");
    // With jobs: refused, removed, then checked again. The kept jobs
    // guessed no task had started, and this build guesses one has, so none
    // is left out of the workers' queue (`checkKeptAhead`): late is queued
    // for a worker, as before.
    let pool = step_ways(&directory, "kept@pool", "jobs", &[]);
    refused(&pool.on);
    assert!(
        !text(&pool.on.stderr).contains("runs with a kept job not queued"),
        "a kept job with another task guess was left out of the queue: {}",
        text(&pool.on.stderr)
    );
    // With none left out of the queue, no run is checked again as a kept
    // job found ahead, then refused.
    assert!(
        !text(&pool.on.stderr).contains("a kept job found ahead, then refused"),
        "late was checked serially: {}",
        text(&pool.on.stderr)
    );
    assert!(pool.misses.contains(&"late".to_string()), "{}", text(&pool.on.stderr));
    // The next build replays what that build kept.
    let merged = build_with(&directory, "jobs@pool", &[]);
    assert!(merged.status.success(), "{}", text(&merged.stderr));
    assert!(refusals(&merged, "late").is_empty(), "refused again: {}", text(&merged.stderr));
    assert!(
        text(&merged.stderr).lines().any(|line| line == "lsc build: check hit late"),
        "late not replayed under D's chain: {}",
        text(&merged.stderr)
    );
    assert!(bytes("jobs@pool") == bytes("off"), "with jobs, other bytes after the replay");
}

/// A `--tests` build's program: two modules, the later calling the
/// earlier's closure, and a test file whose tests hold closures and call
/// both.
const EARLY_TESTED: &str = "pub fn labels(xs: List<str>) -> List<str>:
  xs.map(s => \"PR: \" + s)

pub fn spare() -> int:
  1
";

const LATE_TESTED: &str = "import early

pub fn later() -> str:
  n = early.labels([\"a\"]).length()
  f'later ${n}'
";

const MAIN_TESTED: &str = "import early
import late

fn main[log]():
  log(early.spare())
  log(late.later())
";

const MAIN_TESTS: &str = "import lsc/testing.{expectEqual}
import early
import late

describe \"closures\":
  it \"labels\":
    xs = [1, 2].map(n => n.text())
    expectEqual(xs.length(), early.labels([\"a\", \"b\"]).length())!

  it \"later\":
    expectEqual(late.later(), \"later 1\")!
";

/// A review blocker, the candidate of an audit: a test's inferred return, which the written
/// `main` of a `--tests` build reads. The tests are checked before every
/// module; the written `main`, the loop's last function, is checked on
/// its own in every build and never kept; and a run whose job read a
/// test's return an earlier run wrote is refused (`checkMerge`). First a
/// statement above the closure in `early.labels`, which `late` and the
/// tests call: `late`'s kept job merges, with
/// jobs and with jobs under `verify`. Then a statement above a closure in
/// a test, which moves D(first) (a test's body is in its declarations
/// digest), so no kept job merges. After each, the build gives a
/// cache-off build's bytes, and its tests pass.
#[test]
fn a_statement_above_a_closure_in_a_test_gives_the_bytes_of_a_build_without_the_cache() {
    let directory = scratch("tested-closures");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_TESTED).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_TESTED).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_TESTED).unwrap();
    std::fs::write(directory.join("main.test.lsc"), MAIN_TESTS).unwrap();
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    // The ways in order, kept, jobs (under `verify`) and off; each must
    // pass, give a cache-off build's bytes, and its tests pass.
    let all = |when: &str| -> Vec<Output> {
        let mut built = Vec::new();
        for way in ["kept", "jobs", "off"] {
            let output = build_at(&directory, way, &["--tests"], ".");
            assert!(output.status.success(), "{when}, {way}: {}", text(&output.stderr));
            built.push(output);
        }
        assert!(bytes("kept") == bytes("off"), "{when}, with jobs, other bytes");
        assert!(bytes("jobs") == bytes("off"), "{when}, with jobs under verify, other bytes");
        let ran = output_of(&mut Command::new(directory.join("out-kept/out")));
        assert!(ran.status.success(), "{when}, the tests failed: {}", text(&ran.stdout));
        built
    };
    let merged =
        |built: &Output| text(&built.stderr).contains("lsc build: check hit late: its kept job merged");
    all("cold");
    edit(&directory, "early/early.lsc", "  xs.map(s => ", "  if false: pass\n  xs.map(s => ");
    let body = all("a body edited");
    for (way, built) in ["kept", "jobs"].iter().zip(&body) {
        assert!(merged(built), "{way}: late's kept job not merged: {}", text(&built.stderr));
    }
    edit(
        &directory,
        "main.test.lsc",
        "    xs = [1, 2].map(n => n.text())\n",
        "    if false: pass\n    xs = [1, 2].map(n => n.text())\n",
    );
    let test = all("a test edited");
    assert_ne!(first_digest(&test[0]), first_digest(&body[0]), "a test's edit left D(first)");
    assert!(!merged(&test[0]), "a kept job merged after D(first) moved: {}", text(&test[0].stderr));
}

/// `a_statement_above_a_closure_in_a_test_gives_the_bytes_of_a_build_without_the_cache`
/// under `LSC_MODULE_KEYS=on`: the module keys' D holds no method's
/// declaration, but keeps the tests', with their bodies, so a statement
/// above a closure in a test moves it, no kept job merges after it, and
/// the build gives a cache-off build's bytes, and its tests pass.
#[test]
fn a_test_edited_moves_the_module_keys_d() {
    let directory = scratch("tested-closures-keys");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_TESTED).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_TESTED).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_TESTED).unwrap();
    std::fs::write(directory.join("main.test.lsc"), MAIN_TESTS).unwrap();
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    let both = |when: &str| -> Output {
        let on = build_at(&directory, "keyson", &["--tests"], ".");
        assert!(on.status.success(), "{when}, keyson: {}", text(&on.stderr));
        let off = build_at(&directory, "off", &["--tests"], ".");
        assert!(off.status.success(), "{when}, off: {}", text(&off.stderr));
        assert!(bytes("keyson") == bytes("off"), "{when}, under the module keys, other bytes");
        let ran = output_of(&mut Command::new(directory.join("out-keyson/out")));
        assert!(ran.status.success(), "{when}, the tests failed: {}", text(&ran.stdout));
        on
    };
    let before = both("cold");
    edit(
        &directory,
        "main.test.lsc",
        "    xs = [1, 2].map(n => n.text())\n",
        "    if false: pass\n    xs = [1, 2].map(n => n.text())\n",
    );
    let after = both("a test edited");
    assert_ne!(mk_module_d(&before), "", "no module keys' D: {}", text(&before.stderr));
    assert_ne!(mk_module_d(&before), mk_module_d(&after), "a test's edit left the module keys' D");
    assert!(
        !text(&after.stderr).contains("its kept job merged"),
        "a kept job merged after the module keys' D moved: {}",
        text(&after.stderr)
    );
}

/// A module checked before another, whose functions hold an accessor
/// (`.x`, whose parameter is named by its place, `$it<line>_<col>`) and a
/// `for (a, b, c)` loop (whose hidden item is named the same way,
/// `$for<line>_<col>`); the later module calls the function that holds
/// the accessor. A closure leaves its module only as a block argument,
/// which the callee's check does not read.
const EARLY_PLACES: &str = "pub struct Point:
  x: int
  y: int

pub fn xs(points: List<Point>) -> List<int>:
  points.map(.x)

pub fn sums(items: List<(int, int, int)>) -> int:
  let total = 0
  for (a, b, c) in items:
    now total = total.add(a.add(b, saturate).add(c, saturate), saturate)
  total
";

const LATE_PLACES: &str = "import early

pub fn later(points: List<early.Point>) -> str:
  f'later ${early.xs(points).length()}'

pub fn last() -> str:
  \"last\"
";

const MAIN_PLACES: &str = "import early
import late

fn main[log]():
  points = [early.Point(x: 1, y: 2)]
  log(early.xs(points).length())
  log(early.sums([(1, 2, 3)]))
  log(late.later(points))
  log(late.last())
";

/// Lines added above the accessors and the `for (a, b, c)` loop move the
/// names lsc makes from their places, which the early module's cross
/// digest holds: the codec writes such a name by its stem, as it writes a
/// line not at all, so the later module, which calls the function that
/// holds the accessor, is still replayed, gives the same bytes, and D does
/// not move. Before, every module
/// checked after the edited one missed.
#[test]
fn lines_above_a_place_named_parameter_keep_the_later_modules() {
    let directory = scratch("places");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_PLACES).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_PLACES).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_PLACES).unwrap();
    let cold = step(&directory);
    assert!(cold.on.status.success(), "the program failed: {}", text(&cold.on.stderr));
    for module in ["early", "late"] {
        assert!(cold.misses.contains(&module.to_string()), "{module} not checked: {:?}", cold.misses);
    }
    let d = first_digest(&cold.on);
    edit(
        &directory,
        "early/early.lsc",
        "pub fn xs",
        "// a line above the accessor\n// and another\npub fn xs",
    );
    let moved = step(&directory);
    assert_eq!(moved.misses, names(&["early"]), "{}", text(&moved.on.stderr));
    assert!(moved.hits.contains(&"late".to_string()), "{:?}", moved.hits);
    assert_eq!(first_digest(&moved.on), d, "lines above an accessor moved D");
}

/// Each kind of place-made name alone: an early module with only an
/// accessor (`$it<line>_<col>`), and one with only a `for (a, b, c)` loop
/// (`$for<line>_<col>`), each called from the later module, which the
/// root imports after it, so it is checked after it. Lines added above it
/// keep the later module and D, so each name is written by its stem on
/// its own (`placeNameStem`), not only when the other is there.
#[test]
fn each_place_made_name_alone_keeps_the_later_modules() {
    let cases = [
        (
            "it",
            "pub struct Point:\n  x: int\n  y: int\n\npub fn xs(points: List<Point>) -> List<int>:\n  points.map(.x)\n",
            "pub fn xs",
            "import early\n\npub fn later(points: List<early.Point>) -> str:\n  f'later ${early.xs(points).length()}'\n\npub fn last() -> str:\n  \"last\"\n",
            "import early\nimport late\n\nfn main[log]():\n  points = [early.Point(x: 1, y: 2)]\n  log(late.later(points))\n  log(late.last())\n",
        ),
        (
            "for",
            "pub fn sums(items: List<(int, int, int)>) -> int:\n  let total = 0\n  for (a, b, c) in items:\n    now total = total.add(a.add(b, saturate).add(c, saturate), saturate)\n  total\n\npub fn spare() -> int:\n  1\n",
            "pub fn sums",
            "import early\n\npub fn later() -> str:\n  f'later ${early.sums([(1, 2, 3)])}'\n\npub fn last() -> str:\n  \"last\"\n",
            "import early\nimport late\n\nfn main[log]():\n  log(early.spare())\n  log(late.later())\n  log(late.last())\n",
        ),
    ];
    for (kind, early, above, late, main) in cases {
        let directory = scratch(&format!("place-{kind}"));
        std::fs::create_dir_all(directory.join("early")).unwrap();
        std::fs::create_dir_all(directory.join("late")).unwrap();
        std::fs::write(directory.join("early/early.lsc"), early).unwrap();
        std::fs::write(directory.join("late/late.lsc"), late).unwrap();
        std::fs::write(directory.join("main.lsc"), main).unwrap();
        let cold = step(&directory);
        assert!(cold.on.status.success(), "{kind}: the program failed: {}", text(&cold.on.stderr));
        for module in ["early", "late"] {
            assert!(
                cold.misses.contains(&module.to_string()),
                "{kind}: {module} not checked: {:?}",
                cold.misses
            );
        }
        let d = first_digest(&cold.on);
        edit(&directory, "early/early.lsc", above, &format!("// a line above it\n// and another\n{above}"));
        let moved = step(&directory);
        assert_eq!(moved.misses, names(&["early"]), "{kind}: {}", text(&moved.on.stderr));
        assert!(moved.hits.contains(&"late".to_string()), "{kind}: {:?}", moved.hits);
        assert_eq!(first_digest(&moved.on), d, "{kind}: lines above it moved D");
    }
}

#[test]
fn an_edit_another_module_reads_misses_it() {
    let directory = scratch("reads");
    program(&directory);
    step(&directory);
    let both = |s: &Step, what: &str| {
        for module in ["a", "b"] {
            assert!(s.misses.contains(&module.to_string()), "{what}: {module} replayed: {:?}", s.misses);
        }
    };
    // A callee's parameter type.
    edit(&directory, "a/a.lsc", "fn scale(n: int in 0..100)", "fn scale(n: int in 0..50)");
    both(&step(&directory), "a parameter's type");
    // `fits` for `:`.
    edit(&directory, "a/a.lsc", "label<T: Named>", "label<T fits Named>");
    both(&step(&directory), "fits");
    // A field default, which b's literal takes (`expandSpreads`).
    edit(&directory, "a/a.lsc", "= 3\n", "= 4\n");
    let defaulted = step(&directory);
    both(&defaulted, "a field default");
    // A statement added in a body above the struct with the default and
    // the generic function, each used from b: their ids move, D does not,
    // and where b's kept check holds one of them (`csForeign`) it misses.
    let before = first_digest(&defaulted.on);
    edit(&directory, "a/a.lsc", "    \"dog \" + self.tag\n", "    word = \"dog \"\n    word + self.tag\n");
    let moved = step(&directory);
    assert!(moved.misses.contains(&"a".to_string()), "{:?}", moved.misses);
    assert_eq!(first_digest(&moved.on), before, "a statement in a body moved D");
    // A function added above the struct with the default and above the
    // generic function, each used from b: a's later ids and lines move, but
    // b's key holds only the signatures it can look up, so b keeps its check
    // (`step` compares each build with one that checked every function). (A
    // block function is not built on the native target: lsc stands aside.)
    edit(&directory, "a/a.lsc", "pub struct Point:\n", "pub fn spare() -> int:\n  1\n\npub struct Point:\n");
    let above_struct = step(&directory);
    assert!(above_struct.misses.contains(&"a".to_string()), "{:?}", above_struct.misses);
    assert!(above_struct.hits.contains(&"b".to_string()), "b missed: {:?}", above_struct.misses);
    edit(&directory, "a/a.lsc", "pub fn label", "pub fn spare2() -> int:\n  2\n\npub fn label");
    let above_generic = step(&directory);
    assert!(above_generic.misses.contains(&"a".to_string()), "{:?}", above_generic.misses);
    assert!(above_generic.hits.contains(&"b".to_string()), "b missed: {:?}", above_generic.misses);
}

/// Three modules that need none of each other's names but one: `user`
/// calls `lib.used`, `other` calls nothing, and the root calls `user` and
/// `other`.
const LIB: &str = "pub fn used(n: int in 0..100) -> int in 0..101:
  n + 1

pub fn spare() -> int:
  2
";

const USER: &str = "import lib

pub fn run() -> int:
  lib.used(40)
";

const OTHER: &str = "pub fn solo() -> str:
  \"solo\"
";

const MAIN_NAMES: &str = "import other
import user

fn main[log]():
  log(user.run())
  log(other.solo())
";

fn names_program(directory: &Path) {
    for (file, source) in [("lib/lib.lsc", LIB), ("user/user.lsc", USER), ("other/other.lsc", OTHER)] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), MAIN_NAMES).unwrap();
}

fn appended(directory: &Path, file: &str, text: &str) {
    let path = directory.join(file);
    let mut was = std::fs::read_to_string(&path).unwrap();
    was.push_str(text);
    std::fs::write(&path, was).unwrap();
}

/// A function added where no module holds its name leaves every other
/// module's check kept, and D as it was: its key holds the signatures of
/// the functions its module can look up, not every function's.
#[test]
fn an_added_function_nobody_names_keeps_every_other_module() {
    let directory = scratch("added");
    names_program(&directory);
    let cold = step(&directory);
    let d = first_digest(&cold.on);
    let all = cold.misses.clone();
    let others = |module: &str| -> Vec<String> { all.iter().filter(|m| *m != module).cloned().collect() };
    // At the end of a module `user` reads.
    appended(&directory, "lib/lib.lsc", "\npub fn addedFnOne() -> str:\n  \"one\"\n");
    let at_end = step(&directory);
    assert_eq!(at_end.misses, names(&["lib"]), "an added function at the end of lib");
    assert_eq!(at_end.hits, others("lib"));
    assert_eq!(first_digest(&at_end.on), d, "an added function moved D");
    // In the middle of a module.
    edit(
        &directory,
        "lib/lib.lsc",
        "pub fn spare()",
        "pub fn addedFnTwo() -> str:\n  \"two\"\n\npub fn spare()",
    );
    let in_middle = step(&directory);
    assert_eq!(in_middle.misses, names(&["lib"]), "an added function in the middle of lib");
    assert_eq!(in_middle.hits, others("lib"));
    // In a module nobody reads.
    appended(&directory, "other/other.lsc", "\npub fn addedFnThree() -> str:\n  \"three\"\n");
    let elsewhere = step(&directory);
    assert_eq!(elsewhere.misses, names(&["other"]), "an added function in another module");
    assert_eq!(elsewhere.hits, others("other"));
    // A body edit still misses its own module alone.
    edit(&directory, "lib/lib.lsc", "\"one\"", "\"uno\"");
    let body = step(&directory);
    assert_eq!(body.misses, names(&["lib"]));
    assert_eq!(body.hits, others("lib"));
    // And a function removed again.
    edit(&directory, "other/other.lsc", "\npub fn addedFnThree() -> str:\n  \"three\"\n", "");
    let removed = step(&directory);
    // Each module as an earlier build had it: every check is a kept one.
    assert!(removed.misses.is_empty(), "a removed function: {:?}", removed.misses);
}

/// A function whose name a module holds, even in another module, moves
/// that module's key: a name the module may have looked up and not found
/// is a name it now finds.
#[test]
fn an_added_function_with_a_name_a_module_holds_misses_it() {
    let directory = scratch("collides");
    names_program(&directory);
    let cold = step(&directory);
    assert!(cold.misses.contains(&"user".to_string()), "{:?}", cold.misses);
    // `other.used` shares `lib.used`'s last name, which `user` holds.
    appended(&directory, "other/other.lsc", "\npub fn used() -> int:\n  7\n");
    let collided = step(&directory);
    assert!(collided.misses.contains(&"other".to_string()), "{:?}", collided.misses);
    assert!(collided.misses.contains(&"user".to_string()), "user kept: {:?}", collided.misses);
    // `lib` holds `used` too (its own function), so it misses; the root
    // holds none of `used` and keeps its check.
    assert!(collided.misses.contains(&"lib".to_string()), "{:?}", collided.misses);
    assert!(collided.hits.contains(&"main.lsc".to_string()), "root missed: {:?}", collided.misses);
    // One whose last name is `each`, which a loop looks up as `module::each`.
    appended(&directory, "lib/lib.lsc", "\npub fn each() -> int:\n  1\n");
    let each = step(&directory);
    assert!(each.misses.contains(&"lib".to_string()), "{:?}", each.misses);
    assert!(each.misses.contains(&"user".to_string()), "user kept: {:?}", each.misses);
}

/// A signature a module reads moves its key; a module that reads none of
/// it keeps its check.
#[test]
fn a_changed_signature_misses_its_readers_alone() {
    let directory = scratch("signature");
    names_program(&directory);
    step(&directory);
    // A parameter's name, which the signature holds and `user`, which names
    // `used`, reads. (A signature that made
    // a type the program has not got yet would move D, and every run with it.)
    edit(
        &directory,
        "lib/lib.lsc",
        "pub fn used(n: int in 0..100) -> int in 0..101:\n  n + 1",
        "pub fn used(k: int in 0..100) -> int in 0..101:\n  k + 1",
    );
    let changed = step(&directory);
    assert!(changed.misses.contains(&"lib".to_string()), "{:?}", changed.misses);
    assert!(changed.misses.contains(&"user".to_string()), "user kept: {:?}", changed.misses);
    assert!(changed.hits.contains(&"other".to_string()), "other missed: {:?}", changed.misses);
    // A function none of them names, with another signature.
    edit(&directory, "lib/lib.lsc", "pub fn spare() -> int:", "pub fn spare() -> str:");
    edit(&directory, "lib/lib.lsc", "  2\n", "  \"2\"\n");
    let unread = step(&directory);
    assert_eq!(unread.misses, names(&["lib"]), "a signature nobody reads");
}

/// A free function that another package calls by method syntax
/// (`c.doubled()`, `doubled` being a function of the module that declares
/// `Count`) must be `pub`, which the typer reads from `Program.public`
/// (typer_methods.lsc). D(first) holds no free function's `pub` mark, so
/// the caller's key holds it with the function's signature
/// (`checkNameDigests`): without it, a cached build would keep a passing
/// check of a call the language now refuses.
#[test]
fn a_function_losing_pub_misses_a_caller_in_another_package() {
    let directory = scratch("pub-mark");
    let files: [(&str, &str); 4] = [
        (
            "app/package.lsc",
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [\n    Dep(name: \"greet\", path: \"../greet\")\n  ]\n)\n",
        ),
        ("app/main.lsc", "import greet\n\nfn main[log]():\n  c = greet.Count(n: 2)\n  log(c.doubled())\n"),
        ("greet/package.lsc", "Package(\n  name: \"pacific/greet\"\n  version: \"0.2.0\"\n)\n"),
        (
            "greet/greet.lsc",
            "pub struct Count:\n  n: int in 0..100\n\npub fn doubled(c: Count) -> int in 0..200:\n  c.n * 2\n",
        ),
    ];
    for (file, source) in files {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let lock = output_of(lsc_command().current_dir(&directory).args(["pkg", "lock", "app"]));
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let built = |way: &str| build_at(&directory, way, &["--dev"], "app");
    let (on, off) = (built("on"), built("off"));
    assert!(on.status.success() && off.status.success(), "{}\n{}", text(&on.stderr), text(&off.stderr));
    edit(&directory, "greet/greet.lsc", "pub fn doubled", "fn doubled");
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(!off.status.success(), "a call of a non-pub function built without the cache");
    assert!(text(&off.stderr).contains("not `pub`"), "{}", text(&off.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}", text(&on.stderr));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}", text(&verify.stderr));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
}

/// `pub(package)` is part of a free function's signature digest
/// (check_cache.lsc, `checkSigDigests`) and, like its `pub`, is left out of
/// D's list of marked names: a method call
/// of a `pub(package)` function in a sibling module is kept while the mark
/// stands, and a build that drops the mark, or narrows `pub` to
/// `pub(package)` for a caller in another package, fails as it does without
/// the cache, never as a replayed pass.
#[test]
fn a_function_changing_its_package_mark_misses_its_callers() {
    let directory = scratch("package-mark");
    for (file, source) in [
        ("main.lsc", "import frames\n\nfn main[log]():\n  o = frames.Purchase(id: 2)\n  log(o.double())\n"),
        (
            "frames/f.lsc",
            "pub struct Purchase:\n  id: int in 0..100\n\npub(package) fn double(o: Purchase) -> int in 0..200:\n  o.id * 2\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let built = |way: &str| build_at(&directory, way, &["--dev"], "main.lsc");
    let (on, off) = (built("on"), built("off"));
    assert!(on.status.success() && off.status.success(), "{}\n{}", text(&on.stderr), text(&off.stderr));
    // Unmarked, the function is its module's own: the sibling's cached pass
    // must not be replayed.
    edit(&directory, "frames/f.lsc", "pub(package) fn double", "fn double");
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(!off.status.success(), "a call of an unmarked function built without the cache");
    assert!(text(&off.stderr).contains("not `pub`"), "{}", text(&off.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}", text(&on.stderr));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}", text(&verify.stderr));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
    // And back: the mark restores the build, from the same caches.
    edit(&directory, "frames/f.lsc", "fn double", "pub(package) fn double");
    let on = built("on");
    let off = built("off");
    assert!(on.status.success() && off.status.success(), "{}\n{}", text(&on.stderr), text(&off.stderr));
}

// End-to-end compatibility test for toggling `waits` on a task factory in a
// warm check cache. Note: this is NOT an isolated reproduction of the 3 digest
// gates (`csPutSig`, `canonicalTypeArgDigest`, `signatureText`), because editing
// `fac/fac.lsc` also changes `FileHeader` / codec surfaces that already hash
// `waits` unconditionally; direct unit-level digest tests live in
// `compiler/lsc/waits_declared.test.lsc`.
fn build_at_waits_mode(
    directory: &Path,
    way: &str,
    waits_mode: &str,
    extra: &[&str],
    source: &str,
) -> Output {
    let (switches, cache) = way.split_once('@').unwrap_or((way, way));
    std::fs::create_dir_all(directory.join(format!("out-{way}"))).unwrap();
    let mut command = lsc_command();
    command.env("LSC_CHECK_RELOCATE", "on");
    command.env("LSC_WAITS_DECLARED_ONLY", waits_mode);
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join(format!("cache-{cache}")))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LINK_CODECS")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_DECL_KEYS")
        .env_remove("LSC_CHECK_FILE_GROUPS")
        .env_remove("LSC_CHECK_CODEC_UNIT")
        .env_remove("LSC_CHECK_RUN_MAX")
        .env_remove("LSC_TEST_CHECK_GROUP_FLOOR")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_CHECK_DIGEST_REUSE")
        .env_remove("LSC_CHECK_REPLAY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env_remove("LSC_CHECK_REUSE_REASONS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_LOWER_TAINTED_KEYS")
        .env_remove("LSC_FREE_OFF_PATH")
        .arg("build")
        .args(extra)
        .args([source, "-o", &format!("out-{way}/out")]);
    match switches {
        "verify" => {
            command.env("LSC_CHECK_CACHE", "verify");
        }
        "on" => {
            command.env("LSC_CHECK_CACHE", "on");
        }
        "off" => {
            command.env("LSC_CHECK_CACHE", "off");
        }
        other => panic!("unexpected way in build_at_waits_mode: {other}"),
    }
    output_of(&mut command)
}

#[test]
fn a_task_factory_toggling_waits_rechecks_its_callers_under_off() {
    let directory = scratch("task-factory-waits-off");
    for (file, source) in [
        (
            "main.lsc",
            "import fac\n\nfn main[task, log]() waits:\n  h <= fac.startLater()\n  v <= h\n  log(v)\n",
        ),
        (
            "fac/fac.lsc",
            "fn work[task]() -> int:\n  42\n\npub fn startLater[task]() -> Task<int>:\n  task work()\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let built = |way: &str| build_at_waits_mode(&directory, way, "off", &[], "main.lsc");
    // Without `waits`, `h <= fac.startLater()` joins to `int`, so `v <= h` fails.
    let (on, off) = (built("on"), built("off"));
    assert!(!off.status.success(), "cold without waits should fail");
    assert_eq!(on.status.code(), off.status.code(), "on: {}\noff: {}", text(&on.stderr), text(&off.stderr));
    // Adding `waits` to `fac.startLater` changes `<=` to return `Task<int>`:
    // a warm cache check MUST recheck `main.lsc` and match a cold build.
    edit(
        &directory,
        "fac/fac.lsc",
        "pub fn startLater[task]() -> Task<int>:",
        "pub fn startLater[task]() waits -> Task<int>:",
    );
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(off.status.success(), "cold with waits should succeed: {}", text(&off.stderr));
    assert!(on.status.success(), "warm with waits should succeed: {}", text(&on.stderr));
    assert!(verify.status.success(), "verify with waits should succeed: {}", text(&verify.stderr));
    // Removing `waits` again MUST also recheck `main.lsc` and fail like cold.
    edit(
        &directory,
        "fac/fac.lsc",
        "pub fn startLater[task]() waits -> Task<int>:",
        "pub fn startLater[task]() -> Task<int>:",
    );
    let on = built("on");
    let off = built("off");
    assert!(!off.status.success(), "cold without waits again should fail");
    assert!(!on.status.success(), "warm without waits again must recheck and fail: {}", text(&on.stderr));
}

/// `pub` narrowed to `pub(package)`: a caller in another package, whose
/// check was kept, fails as it does without the cache.
#[test]
fn a_function_narrowed_to_its_package_misses_a_caller_in_another_package() {
    let directory = scratch("package-narrow");
    for (file, source) in [
        (
            "app/package.lsc",
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [\n    Dep(name: \"greet\", path: \"../greet\")\n  ]\n)\n",
        ),
        ("app/main.lsc", "import greet\n\nfn main[log]():\n  c = greet.Count(n: 2)\n  log(c.doubled())\n"),
        ("greet/package.lsc", "Package(\n  name: \"pacific/greet\"\n  version: \"0.2.0\"\n)\n"),
        (
            "greet/greet.lsc",
            "pub struct Count:\n  n: int in 0..100\n\npub fn doubled(c: Count) -> int in 0..200:\n  c.n * 2\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let lock = output_of(lsc_command().current_dir(&directory).args(["pkg", "lock", "app"]));
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let built = |way: &str| build_at(&directory, way, &["--dev"], "app");
    let (on, off) = (built("on"), built("off"));
    assert!(on.status.success() && off.status.success(), "{}\n{}", text(&on.stderr), text(&off.stderr));
    edit(&directory, "greet/greet.lsc", "pub fn doubled", "pub(package) fn doubled");
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(!off.status.success(), "a call of a pub(package) function built from another package");
    assert!(text(&off.stderr).contains("`doubled` is `pub(package)`"), "{}", text(&off.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}", text(&on.stderr));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}", text(&verify.stderr));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
}

/// A private function added to a dependency package leaves every other
/// module's check kept, and D as it was. `Program.packages` maps each
/// function to its package; D held the whole map, so any function added
/// in a package moved every run's key (0 of 36 kept on the CI service
/// after a private function added to its `cicore` dependency). A free
/// function's package is now in the digest of the modules that can look
/// it up (`checkSigDigests`), as its `pub` mark is.
#[test]
fn a_private_function_added_to_a_package_keeps_every_other_module() {
    let directory = scratch("package-add");
    let files: [(&str, &str); 4] = [
        (
            "app/package.lsc",
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [\n    Dep(name: \"greet\", path: \"../greet\")\n  ]\n)\n",
        ),
        (
            "app/main.lsc",
            "import greet\n\nfn main[log]():\n  c = greet.Count(n: 2)\n  log(greet.doubled(c))\n",
        ),
        ("greet/package.lsc", "Package(\n  name: \"pacific/greet\"\n  version: \"0.2.0\"\n)\n"),
        (
            "greet/greet.lsc",
            "pub struct Count:\n  n: int in 0..100\n\npub fn doubled(c: Count) -> int in 0..200:\n  c.n * 2\n",
        ),
    ];
    for (file, source) in files {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let lock = output_of(lsc_command().current_dir(&directory).args(["pkg", "lock", "app"]));
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let built = |way: &str| build_at(&directory, way, &["--dev"], "app");
    let cold = built("on");
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let all = logged(&cold, "miss");
    assert!(all.iter().any(|m| m == "app/main.lsc"), "app's check made: {all:?}");
    let d = first_digest(&cold);
    // The same edit the nightly's edit-verify makes to the CI service's core: a
    // private function at the end of the dependency's file.
    appended(&directory, "greet/greet.lsc", "\nfn editVerifyAdded() -> int:\n  1\n");
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}", text(&on.stderr));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}", text(&verify.stderr));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
    assert_eq!(first_digest(&on), d, "a private function added to a package moved D");
    // app names no function the edit added, so its check is kept; any
    // miss is greet's own.
    let misses = logged(&on, "miss");
    assert!(misses.iter().all(|m| m.contains("greet")), "only greet's check is made again: {misses:?}");
    let hits = logged(&on, "hit");
    assert!(hits.iter().any(|m| m == "app/main.lsc"), "app's check is kept: {hits:?}");
}

/// A `pub(package)` function added to a dependency package leaves D as it
/// was and every other module's check kept: its mark is left out of D's list
/// of marked names, as a free function's `pub` is (check_cache.lsc), so a
/// function added with the mark does not move every key.
#[test]
fn a_package_function_added_to_a_package_keeps_every_other_module() {
    let directory = scratch("package-mark-add");
    for (file, source) in [
        (
            "app/package.lsc",
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [\n    Dep(name: \"greet\", path: \"../greet\")\n  ]\n)\n",
        ),
        (
            "app/main.lsc",
            "import greet\n\nfn main[log]():\n  c = greet.Count(n: 2)\n  log(greet.doubled(c))\n",
        ),
        ("greet/package.lsc", "Package(\n  name: \"pacific/greet\"\n  version: \"0.2.0\"\n)\n"),
        (
            "greet/greet.lsc",
            "pub struct Count:\n  n: int in 0..100\n\npub fn doubled(c: Count) -> int in 0..200:\n  c.n * 2\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let lock = output_of(lsc_command().current_dir(&directory).args(["pkg", "lock", "app"]));
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let built = |way: &str| build_at(&directory, way, &["--dev"], "app");
    let cold = built("on");
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let d = first_digest(&cold);
    appended(&directory, "greet/greet.lsc", "\npub(package) fn editVerifyAdded() -> int:\n  1\n");
    let on = built("on");
    let verify = built("verify");
    let off = built("off");
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert_eq!(on.status.code(), off.status.code(), "on: {}", text(&on.stderr));
    assert_eq!(verify.status.code(), off.status.code(), "verify: {}", text(&verify.stderr));
    assert_eq!(printed(&on), printed(&off), "on and off printed otherwise");
    assert_eq!(first_digest(&on), d, "a pub(package) function added to a package moved D");
    let misses = logged(&on, "miss");
    assert!(misses.iter().all(|m| m.contains("greet")), "only greet's check is made again: {misses:?}");
    let hits = logged(&on, "hit");
    assert!(hits.iter().any(|m| m == "app/main.lsc"), "app's check is kept: {hits:?}");
}

/// A function another module calls, removed or renamed: the caller's key
/// moves (its name list holds the old name), and the build fails as it does
/// without the cache.
#[test]
fn a_removed_or_renamed_function_misses_its_caller_and_fails_alike() {
    let directory = scratch("renamed");
    names_program(&directory);
    step(&directory);
    edit(&directory, "lib/lib.lsc", "pub fn used(", "pub fn usedAway(");
    let renamed = step(&directory);
    assert!(!renamed.on.status.success(), "a call of a renamed function built");
    assert!(printed(&renamed.on).contains("used"), "{}", printed(&renamed.on));
}

const SHAPES: &str = "pub struct Sq:
  n: int in 0..100

  fn scaled(self) -> int in 0..200:
    self.n * 2

pub fn make() -> Sq:
  Sq(n: 3)
";

const SHAPES_FREE: &str = "pub struct Sq:
  n: int in 0..100

pub fn scaled(s: Sq) -> int in 0..200:
  s.n * 2

pub fn make() -> Sq:
  Sq(n: 3)
";

const SHAPES_USER: &str = "import shapes

pub fn run() -> int:
  s = shapes.make()
  s.scaled()
";

const SHAPES_MAIN: &str = "import user2

fn main[log]():
  log(user2.run())
";

/// `s.scaled()` on a `Sq` first calls the struct's method; when the method
/// becomes a free function of `shapes`, the same text resolves through
/// `shapes::scaled`. Sq's declaration loses a method, which moves D(first),
/// so every module misses, and the build gives a cache-off build's bytes.
/// (The `module::m` part of the name rule is held by
/// `a_function_losing_pub_misses_a_caller_in_another_package`, where D does
/// not move.)
#[test]
fn a_method_that_becomes_a_free_function_misses_its_caller() {
    let directory = scratch("method-free");
    for (file, source) in [("shapes/shapes.lsc", SHAPES), ("user2/user2.lsc", SHAPES_USER)] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), SHAPES_MAIN).unwrap();
    let first = step(&directory);
    let d = first_digest(&first.on);
    std::fs::write(directory.join("shapes/shapes.lsc"), SHAPES_FREE).unwrap();
    let changed = step(&directory);
    assert!(changed.on.status.success(), "{}", text(&changed.on.stderr));
    assert_ne!(first_digest(&changed.on), d, "a struct that lost a method left D(first)");
    assert!(changed.misses.contains(&"user2".to_string()), "user2 kept: {:?}", changed.misses);
}

/// A root function named like a built-in method a module uses (`fn trim`
/// beside `s.trim()`): the module's name list holds it, so the module
/// misses (a root function is not in scope there, so the check does not
/// change, but the key does not need to know that).
#[test]
fn a_root_function_named_like_a_built_in_method_misses_its_user() {
    let directory = scratch("builtin");
    names_program(&directory);
    appended(&directory, "user/user.lsc", "\npub fn trimmed() -> str:\n  \" x \".trim()\n");
    step(&directory);
    appended(&directory, "main.lsc", "\nfn trim(s: str) -> str:\n  s\n");
    let collided = step(&directory);
    assert!(collided.on.status.success(), "{}", text(&collided.on.stderr));
    assert!(collided.misses.contains(&"user".to_string()), "user kept: {:?}", collided.misses);
}

/// The warning lines a build or a check printed, in order.
fn warning_lines(printed: &str) -> Vec<String> {
    printed.lines().filter(|line| line.contains("warning")).map(str::to_string).collect()
}

#[test]
fn a_module_that_warns_is_kept_and_warns_again() {
    let directory = scratch("warns");
    program(&directory);
    step(&directory);
    // A function that holds a capability it never uses, a `?:` whose value
    // is never null, which reads a's return type, a local whose name is not
    // snake_case, and a `gpu` function's plain `int` result and conversion
    // (the second reads the resolved method): five warnings in b, each
    // found after the body loop from the state its replay restores.
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later()",
        "pub fn spare[clock]() -> int:\n  1\n\npub fn sure() -> int:\n  a.scale(2) ?: 0\n\npub fn tally() -> int:\n  myCount = 4\n  myCount\n\npub gpu fn widen(i: uint32) -> int:\n  i.to(int, wrap)\n\npub fn later()",
    );
    let warned = step(&directory);
    let warnings = warning_lines(&printed(&warned.on));
    assert_eq!(warnings.len(), 5, "not five warnings: {}", printed(&warned.on));
    // The next edit build replays b's kept check and prints the same
    // warnings (`step` holds them to the build without the cache's).
    edit(&directory, "main.lsc", "\"shown\"", "\"shown again\"");
    let again = step(&directory);
    assert!(again.hits.contains(&"b".to_string()), "b checked again: {:?}", again.misses);
    assert!(again.hits.contains(&"a".to_string()), "{:?}", again.hits);
    assert_eq!(warning_lines(&printed(&again.on)), warnings);
    assert_eq!(again.on.status.code(), warned.on.status.code());
    // An edit in a that leaves the `?:` a fallback to use: b's `?:`
    // warning goes, though `sure` did not change (b's and main's other
    // calls of `scale` take a `?:` so the program still checks).
    edit(
        &directory,
        "a/a.lsc",
        "pub fn scale(n: int in 0..100) -> int in 0..200:\n  n * 2\n",
        "pub fn scale(n: int in 0..100) -> int | null:\n  n * 2\n",
    );
    edit(&directory, "main.lsc", "log(a.scale(1))", "log(a.scale(1) ?: 0)");
    edit(&directory, "b/b.lsc", "  a.scale(21)\n", "  a.scale(21) ?: 0\n");
    let other = step(&directory);
    let left = warning_lines(&printed(&other.on));
    assert_eq!(left.len(), 4, "not four warnings: {}", printed(&other.on));
    assert!(left.iter().all(|w| !w.contains("?:")), "the `?:` warning stayed: {left:?}");
    // b's own edit that removes a warning is seen, and the build after
    // it, with b replayed, prints the ones left.
    edit(&directory, "b/b.lsc", "pub fn spare[clock]()", "pub fn spare()");
    let fewer = step(&directory);
    assert!(fewer.misses.contains(&"b".to_string()), "b replayed: {:?}", fewer.hits);
    let rest = warning_lines(&printed(&fewer.on));
    assert_eq!(rest.len(), 3, "not three warnings: {}", printed(&fewer.on));
    edit(&directory, "main.lsc", "\"shown again\"", "\"shown once more\"");
    let after = step(&directory);
    assert!(after.hits.contains(&"b".to_string()), "b checked again: {:?}", after.misses);
    assert_eq!(warning_lines(&printed(&after.on)), rest);
}

/// A run whose body loop writes a warning into its delta (here a call
/// that passes `clock` to a callee that needs none: `passed_unused`, as
/// tests/check_jobs/unquiet has it) is kept, since the warning sits on
/// its module's own lines (`csKeepable`): the next edit build reads its
/// run back and prints the same warning, word for word.
#[test]
fn a_run_whose_loop_warns_is_kept_and_its_warning_replayed() {
    let directory = scratch("unquiet");
    program(&directory);
    step(&directory);
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later()",
        "pub fn passes[clock]() -> int:\n  a.scale[clock](3)\n\npub fn later()",
    );
    let warned = step(&directory);
    let warnings = warning_lines(&printed(&warned.on));
    assert!(!warnings.is_empty(), "no warning: {}", printed(&warned.on));
    assert!(
        text(&warned.on.stderr).contains("lsc build: check kept warned b"),
        "no kept-warned line: {}",
        text(&warned.on.stderr)
    );
    edit(&directory, "main.lsc", "\"shown\"", "\"shown again\"");
    let again = step(&directory);
    assert!(again.hits.contains(&"b".to_string()), "b checked again: {:?}", again.misses);
    assert!(again.hits.contains(&"a".to_string()), "{:?}", again.hits);
    assert_eq!(warning_lines(&printed(&again.on)), warnings);
    // A free function added anywhere could change a warning's help (the
    // names in scope), so b, which warned, is checked again (its guard,
    // `checkNamesGuard`), and a, which did not, is kept.
    edit(&directory, "main.lsc", "fn main", "fn addedElsewhere() -> int:\n  1\n\nfn main");
    let added = step(&directory);
    assert!(added.misses.contains(&"b".to_string()), "b replayed across an added function: {:?}", added.hits);
    assert!(added.hits.contains(&"a".to_string()), "{:?}", added.misses);
    assert_eq!(warning_lines(&printed(&added.on)), warnings);
}

#[test]
fn an_error_reports_as_without_the_cache() {
    let directory = scratch("errors");
    program(&directory);
    step(&directory);
    edit(&directory, "b/b.lsc", "  \"later\"\n", "  1\n");
    let failed = step(&directory);
    assert!(!failed.on.status.success());
    assert!(printed(&failed.on).contains("error"), "{}", printed(&failed.on));
    // Fixed, with new text so the executable is not the first build's, a's
    // kept check is still there.
    edit(&directory, "b/b.lsc", "  1\n", "  \"later!\"\n");
    let fixed = step(&directory);
    assert!(fixed.hits.contains(&"a".to_string()), "{:?}", fixed.hits);
}

/// The check cache's entries in `directory/cache-<way>`, by the first line
/// of their meta files.
fn check_entries(directory: &Path, way: &str) -> Vec<PathBuf> {
    let dir = directory.join(format!("cache-{way}/lsc/build"));
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-check-cache 11")
        })
        .collect();
    out.sort();
    out
}

/// A change made to an entry's bytes, given them; and its name.
type Damage = (&'static str, fn(&[u8]) -> Vec<u8>);

#[test]
fn a_damaged_entry_is_a_miss() {
    use std::os::unix::fs::MetadataExt;
    let directory = scratch("damaged");
    program(&directory);
    step(&directory);
    let damages: Vec<Damage> = vec![
        ("cut in half", |bytes| bytes[..bytes.len() / 2].to_vec()),
        ("cut by a byte", |bytes| bytes[..bytes.len() - 1].to_vec()),
        ("one byte more", |bytes| [bytes, &[0u8][..]].concat()),
        ("not an entry", |_| vec![0xff; 4096]),
        ("empty", |_| Vec::new()),
    ];
    for (i, (what, damage)) in damages.into_iter().enumerate() {
        let entries = check_entries(&directory, "on");
        assert!(!entries.is_empty(), "{what}: no entries");
        // Each entry damaged, with its meta file made to name the damaged
        // file, so only what it holds can tell.
        for entry in &entries {
            let damaged = damage(&std::fs::read(entry).unwrap());
            std::fs::write(entry, &damaged).unwrap();
            let meta = entry.with_extension("meta");
            let kept = std::fs::read_to_string(&meta).unwrap();
            let info = std::fs::metadata(entry).unwrap();
            let named = format!(
                "{} {} {} {}",
                info.size(),
                info.ino(),
                info.mtime() * 1_000_000_000 + info.mtime_nsec(),
                info.ctime() * 1_000_000_000 + info.ctime_nsec()
            );
            let mut lines: Vec<&str> = kept.split('\n').collect();
            lines[1] = &named;
            std::fs::write(&meta, lines.join("\n")).unwrap();
            // Sealed again, as lsc seals what it writes (cache.lsc,
            // `cacheSealedWrite`), so the meta file's seal does not tell.
            cache_seal::reseal_meta(&meta);
        }
        edit(&directory, "main.lsc", "\"shown", &format!("\"shown {i}"));
        let built = step(&directory);
        assert!(built.on.status.success(), "{what}");
        assert!(built.hits.is_empty(), "{what}: replayed {:?}", built.hits);
    }
}

#[test]
fn off_and_verify_keep_no_executable() {
    let directory = scratch("switches");
    program(&directory);
    for way in ["off-check", "verify"] {
        for _ in 0..2 {
            let mut command = lsc_command();
            // Relocation on, as these tests check it, whatever lsc's default.
            command.env("LSC_CHECK_RELOCATE", "on");
            command
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join(format!("cache-{way}")))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_LOWER_CACHE")
                .env("LSC_CHECK_CACHE", if way == "verify" { "verify" } else { "off" })
                .args(["build", "main.lsc", "-o", "out"]);
            let output = output_of(&mut command);
            let err = text(&output.stderr);
            assert!(output.status.success(), "{err}");
            assert!(err.lines().any(|line| line == "lsc build: cache miss"), "{way}: {err}");
            assert!(!err.lines().any(|line| line == "lsc build: cache hit"), "{way}: {err}");
        }
    }
    assert!(check_entries(&directory, "off-check").is_empty(), "=off kept a check");
    assert!(!check_entries(&directory, "verify").is_empty(), "=verify kept no check");
}

/// An `LSC_CHECK_CACHE` other than `off`, `verify` and `on` is refused by
/// `lsc build` and `lsc check`, with the build cache on or off, as
/// `LSC_LOWER_CACHE`'s and `LSC_LINK_CACHE`'s are: before, it was read as
/// `on`, so a misspelt `verify` checked nothing.
#[test]
fn an_unknown_mode_is_refused() {
    let directory = scratch("unknown-mode");
    program(&directory);
    for command_word in ["build", "check"] {
        for cache in ["on", "off"] {
            let mut command = lsc_command();
            // Relocation on, as these tests check it, whatever lsc's default.
            command.env("LSC_CHECK_RELOCATE", "on");
            command
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache-unknown"))
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env_remove("LSC_BUILD_CACHE_LOG")
                .env_remove("LSC_LOWER_CACHE")
                .env_remove("LSC_LINK_CACHE")
                .env("LSC_CHECK_CACHE", "verfy")
                .arg(command_word)
                .arg("main.lsc");
            if command_word == "build" {
                command.args(["-o", "out-unknown"]);
            }
            if cache == "off" {
                command.env("LSC_BUILD_CACHE", "off");
            } else {
                command.env_remove("LSC_BUILD_CACHE");
            }
            let output = output_of(&mut command);
            let err = text(&output.stderr);
            assert!(!output.status.success(), "{command_word}, cache {cache}: {err}");
            assert!(
                err.contains(
                    "error: LSC_CHECK_CACHE=verfy is not a mode of lsc's check cache: write off, verify or on, or leave it unset for on"
                ),
                "{command_word}, cache {cache}: {err}"
            );
        }
    }
    assert!(!directory.join("out-unknown").exists(), "a refused build wrote its output");
}

/// What the executable the build with the check cache made prints.
fn ran(directory: &Path) -> String {
    let output = output_of(&mut Command::new(directory.join("out-on/out")));
    assert!(output.status.success(), "out-on/out: {}", text(&output.stderr));
    text(&output.stdout)
}

/// A check resolves `build.get` to its stamp's value (typer.lsc,
/// `buildCall`), which a kept check holds, so the stamps are in D(first):
/// a build with other stamps misses the executable cache and checks every
/// module again, and a build with the same stamps keeps them.
#[test]
fn another_stamp_checks_every_module_again() {
    let directory = scratch("stamps");
    program(&directory);
    // In b's first function: the loop's last function, b's `later`, is
    // checked every build.
    edit(&directory, "b/b.lsc", "  \"hello\"\n", "  build.get(\"commit\") ?: \"unstamped\"\n");
    let first = step_with(&directory, &["--stamp", "commit=stamp-one"]);
    assert!(first.misses.contains(&"b".to_string()), "{:?}", first.misses);
    assert!(ran(&directory).contains("stamp-one\n"), "{}", ran(&directory));
    let second = step_with(&directory, &["--stamp", "commit=stamp-two"]);
    assert!(second.hits.is_empty(), "a build with another stamp replayed {:?}", second.hits);
    let out = ran(&directory);
    assert!(out.contains("stamp-two\n") && !out.contains("stamp-one"), "{out}");
    // The same stamp, and an edit in main.lsc: b's check is kept.
    edit(&directory, "main.lsc", "\"shown\"", "\"shown!\"");
    let third = step_with(&directory, &["--stamp", "commit=stamp-two"]);
    assert!(third.hits.contains(&"b".to_string()), "{:?}", third.hits);
    assert!(ran(&directory).contains("stamp-two\n"), "{}", ran(&directory));
}

/// A struct test whose subject or target holds a type parameter is checked
/// against each call's types once every function is checked (typer.lsc,
/// `genericDowncastChanges`), from the tests each run noted
/// (`generic_tests`), though the test's module is replayed. A call that
/// another module adds and that makes the test look inside a `Shape` for a
/// `Box<Channel<int>>` was refused before downcast markers kept a channel's
/// ranges; it now builds, and the test tells a `Box<Channel<int>>` from a
/// `Box<Channel<int in 0..5>>` at run time (`Env.downcastMarker`).
#[test]
fn a_replayed_generic_test_still_meets_each_call() {
    let directory = scratch("generic-tests");
    program(&directory);
    edit(
        &directory,
        "a/a.lsc",
        "  v.name()\n",
        "  v.name()

pub interface Shape:
  fn area(self) -> int

pub struct Box<T> impl Shape:
  value: T

  fn area(self) -> int:
    1

pub fn holds<T, U>(x: T, u: U) -> bool:
  x is Box<U>

pub fn via<V>(v: V, ch: Channel<int>) -> bool:
  holds(v, ch)
",
    );
    // The call is in b, checked after a, and before b's `later`, the
    // loop's last function, which every build checks.
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later() -> str:\n",
        "pub fn boxed() -> bool:
  ch = Channel<int>(capacity: 4)
  shape = a.Box(value: ch) as a.Shape
  a.via(shape.area(), ch)

pub fn later() -> str:
",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(b.boxed())\n");
    let first = step(&directory);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    assert!(first.misses.contains(&"a".to_string()), "{:?}", first.misses);
    // `via` now makes `x` a `Shape` that holds a `Box<Channel<int>>`: a's
    // check is kept, the test meets the call, and it is true.
    edit(&directory, "b/b.lsc", "a.via(shape.area(), ch)", "a.via(shape, ch)");
    let looked = step(&directory);
    assert!(looked.hits.contains(&"a".to_string()), "a checked again: {:?}", looked.misses);
    assert!(looked.on.status.success(), "{}", text(&looked.on.stderr));
    let out = ran(&directory);
    assert!(out.starts_with("true\n"), "{out}");
    // A `Box<Channel<int in 0..5>>` is no `Box<Channel<int>>` to it.
    edit(
        &directory,
        "b/b.lsc",
        "  shape = a.Box(value: ch) as a.Shape\n",
        "  smalls = Channel<int in 0..5>(capacity: 4)\n  shape = a.Box(value: smalls) as a.Shape\n",
    );
    let other = step(&directory);
    assert!(other.hits.contains(&"a".to_string()), "a checked again: {:?}", other.misses);
    assert!(other.on.status.success(), "{}", text(&other.on.stderr));
    let out = ran(&directory);
    assert!(out.starts_with("false\n"), "{out}");
}

/// An `as` whose target holds a type parameter narrows in each
/// instance, and is refused where an instance's target has a range the
/// runtime marker cannot see (`GenericTest.narrows`, then
/// `narrowingRefusal`): a call that another module adds and that gives
/// the target a range fails the build, though the `as`'s module is
/// replayed.
#[test]
fn a_replayed_narrowing_still_meets_each_call() {
    let directory = scratch("narrowings");
    program(&directory);
    edit(
        &directory,
        "a/a.lsc",
        "  v.name()\n",
        "  v.name()

pub interface Shape:
  fn area(self) -> int

pub struct Box<T> impl Shape:
  value: T

  fn area(self) -> int:
    1

pub fn narrowed<T>(s: Shape, t: T) -> T:
  if found := s as Box<T>:
    return found.value
  t
",
    );
    // The call is in b, checked after a, and before b's `later`, the
    // loop's last function, which every build checks.
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later() -> str:\n",
        "pub fn narrowedFrom(n: int in 0..9) -> int:
  n

pub fn later() -> str:
",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(b.narrowedFrom(4))\n");
    let first = step(&directory);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    assert!(first.misses.contains(&"a".to_string()), "{:?}", first.misses);
    // A call in b's body (a declaration's edit would move D(first)) now
    // gives `T` the parameter's range, which `Box<T>`'s marker drops:
    // a's check is kept, and the build fails as it does without the cache.
    edit(
        &directory,
        "b/b.lsc",
        "-> int:\n  n\n",
        "-> int:\n  shape = a.Box(value: n) as a.Shape\n  a.narrowed(shape, n)\n",
    );
    let refused = step(&directory);
    assert!(refused.hits.contains(&"a".to_string()), "a checked again: {:?}", refused.misses);
    assert!(!refused.on.status.success(), "the call was not refused: {}", text(&refused.on.stderr));
    assert!(
        printed(&refused.on).contains("from the same type with other ranges"),
        "{}",
        printed(&refused.on)
    );
}

/// A change in place of a binding whose declared type is a type
/// parameter, narrowed by a struct test, is noted where its function is
/// checked (`Typer.generic_changes`) and refused per instance, after the
/// loop. A call that makes the parameter an interface holding that struct
/// fails the build, though the change's module is replayed.
#[test]
fn a_replayed_generic_change_still_meets_each_call() {
    let directory = scratch("generic-changes");
    program(&directory);
    edit(
        &directory,
        "a/a.lsc",
        "  v.name()\n",
        "  v.name()

pub interface Shape:
  fn area(self) -> int

pub struct Sq impl Shape:
  mut side: int

  fn area(self) -> int:
    self.side

pub fn grow<T>(x: T) -> int:
  mut y = x
  if y is Sq:
    now y.side = 5
    return y.side
  0
",
    );
    // The call is in b, checked after a, and before b's `later`, the
    // loop's last function, which every build checks. b makes the
    // `Shape` from the first build on: a body that first made it would
    // add types before the loop and move D(first), so every module would
    // miss.
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later() -> str:\n",
        "pub fn grownFrom(n: int) -> int:
  shape = a.Sq(side: n) as a.Shape
  shape.area()

pub fn later() -> str:
",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(b.grownFrom(4))\n");
    let first = step(&directory);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    assert!(first.misses.contains(&"a".to_string()), "{:?}", first.misses);
    // A call in b's body (a declaration's edit would move D(first)) now
    // makes `T` a `Shape` that may hold the `Sq` that `grow` changes in
    // place: a's check is kept, and the build fails as it does without the
    // cache.
    edit(&directory, "b/b.lsc", "  shape.area()\n", "  a.grow(shape)\n");
    let refused = step(&directory);
    assert!(refused.hits.contains(&"a".to_string()), "a checked again: {:?}", refused.misses);
    assert!(!refused.on.status.success(), "the change was not refused: {}", text(&refused.on.stderr));
    assert!(printed(&refused.on).contains("which cannot change in place"), "{}", printed(&refused.on));
}

/// Optional capabilities: each call's
/// mask (`capability_masks`) and each check (`capability_checks`) are kept
/// with their module's check and the lowering, and an edit to a callee's
/// optional list, adding one or reordering them, reaches every caller's
/// kept mask: the cached builds give the bytes and the output of a build
/// with no cache (found in review).
/// Module c's functions with a check of an optional capability, a `?.`
/// on one and a call that forwards one (`capability_checks` and
/// `capability_masks` both filled).
const C_FS: &str = "pub fn peek[fs.read?](path: str) -> str:
  got <= fs?.readTextStrict(path)
  if got is str: return \"read\"
  if got is IoError: return \"missing\"
  \"absent\"

pub fn relay[fs.read?](path: str) -> str:
  got <= peek(path)
  got
";

#[test]
fn an_edit_to_an_optional_list_reaches_each_kept_mask() {
    let directory = scratch("optional-masks");
    program(&directory);
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(
        directory.join("c/c.lsc"),
        "pub fn probe[env?]() -> str:\n  if env != null: \"env present\" else: \"env absent\"\n\n"
            .to_string()
            + C_FS,
    )
    .unwrap();
    edit(
        &directory,
        "b/b.lsc",
        "import a\n",
        "import a
import c

pub fn withEnv[env]() -> str:
  c.probe()

pub fn without() -> str:
  c.probe()

pub fn relayed[fs.read](path: str) -> str:
  got <= c.relay(path)
  got
",
    );
    edit(&directory, "main.lsc", "import b\n", "import b\nimport c\n");
    edit(
        &directory,
        "main.lsc",
        "fn main[log]():\n",
        "fn main[log, env, fs.read]():
  log(\"b with env: \" + b.withEnv())
  log(\"b without: \" + b.without())
  log(\"main: \" + c.probe())
  seen <= b.relayed(\"/lsc-optional-no-such-file\")
  log(\"relayed: \" + seen)
  none <= c.relay[](\"/lsc-optional-no-such-file\")
  log(\"relayed with none: \" + none)
",
    );
    let first = step(&directory);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    let jobs = jobs_step(&directory);
    assert!(jobs.status.success(), "{}", text(&jobs.stderr));
    let out = ran(&directory);
    for line in [
        "b with env: env present\n",
        "b without: env absent\n",
        "main: env present\n",
        "relayed: missing\n",
        "relayed with none: absent\n",
    ] {
        assert!(out.contains(line), "{out}");
    }
    // Another optional capability first: each caller's mask gains a bit
    // and `env`'s moves.
    edit(
        &directory,
        "c/c.lsc",
        "pub fn probe[env?]() -> str:\n  if env != null: \"env present\" else: \"env absent\"\n",
        "pub fn probe[log?, env?]() -> str:
  said = if log != null: \"log, \" else: \"no log, \"
  said + (if env != null: \"env present\" else: \"env absent\")
",
    );
    let added = step(&directory);
    assert!(added.on.status.success(), "{}", text(&added.on.stderr));
    let out = ran(&directory);
    for line in
        ["b with env: no log, env present\n", "b without: no log, env absent\n", "main: log, env present\n"]
    {
        assert!(out.contains(line), "{out}");
    }
    // The same two, the other way round.
    edit(&directory, "c/c.lsc", "probe[log?, env?]", "probe[env?, log?]");
    let reordered = step(&directory);
    assert!(reordered.on.status.success(), "{}", text(&reordered.on.stderr));
    let reordered_jobs = jobs_step(&directory);
    assert!(reordered_jobs.status.success(), "{}", text(&reordered_jobs.stderr));
    let out = ran(&directory);
    for line in
        ["b with env: no log, env present\n", "b without: no log, env absent\n", "main: log, env present\n"]
    {
        assert!(out.contains(line), "{out}");
    }
    // An edit in main's body alone: b's and c's checks are kept, with
    // their masks and checks, and the output is the same.
    edit(&directory, "main.lsc", "\"shown\"", "\"shown!\"");
    let kept = step(&directory);
    assert!(kept.hits.contains(&"b".to_string()), "{:?}", kept.hits);
    assert!(ran(&directory).contains("b with env: no log, env present\n"), "{}", ran(&directory));
}

/// A call of a struct's method that no call expression shows, as
/// through a method table, is noted where its function is checked
/// (`Typer.dispatch_sites`) and given each call's types once every
/// function is checked (`implicitCalls`): a call that another module adds
/// and that makes the method's map key a float fails the build, though
/// the noting module is replayed.
#[test]
fn a_replayed_dispatch_still_meets_each_call() {
    let directory = scratch("dispatches");
    program(&directory);
    edit(
        &directory,
        "a/a.lsc",
        "  v.name()\n",
        "  v.name()

pub interface Counter:
  fn count(self) -> int

pub struct Bag<K> impl Counter:
  k: K

  fn count(self) -> int:
    m: Map<K, int> = Map<K, int>()
    m.length()

pub fn tally<K>(k: K) -> int:
  c = Bag(k: k) as Counter
  c.count()
",
    );
    // The call is in b, checked after a, and before b's `later`, the
    // loop's last function, which every build checks.
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later() -> str:\n",
        "pub fn tallied() -> int:
  a.tally(3)

pub fn later() -> str:
",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(b.tallied())\n");
    let first = step(&directory);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    assert!(first.misses.contains(&"a".to_string()), "{:?}", first.misses);
    // `tally` now makes `K` a float, which its method table's `count`
    // keys a map by: a's check is kept, and the build fails as it does
    // without the cache.
    edit(&directory, "b/b.lsc", "a.tally(3)", "a.tally(1.5)");
    let refused = step(&directory);
    assert!(refused.hits.contains(&"a".to_string()), "a checked again: {:?}", refused.misses);
    assert!(!refused.on.status.success(), "the call was not refused: {}", text(&refused.on.stderr));
    assert!(printed(&refused.on).contains("floats are not map keys"), "{}", printed(&refused.on));
}

/// One way to check, as `build_with` builds: `lsc check` with `extra`,
/// its log on, but for `off`, the check without the cache as a user runs
/// it; `quiet`, which checks with the cache of `on` and no log; and
/// `plain`, with a cache of its own and no log, so its first check is
/// cold.
fn check_with(directory: &Path, way: &str, extra: &[&str]) -> Output {
    check_with_env(directory, way, extra, &[])
}

/// `check_with`, with `env` set on the check, as `LSC_LINK_CACHE`.
fn check_with_env(directory: &Path, way: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    let cache = if way == "quiet" { "on" } else { way };
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join(format!("cache-{cache}")))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_DECL_KEYS")
        .env_remove("LSC_CHECK_FILE_GROUPS")
        .env_remove("LSC_CHECK_CODEC_UNIT")
        .env_remove("LSC_CHECK_RUN_MAX")
        .env_remove("LSC_TEST_CHECK_GROUP_FLOOR")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env_remove("LSC_CHECK_REUSE_REASONS")
        // Pinned (`CHECK_CPU_WORKERS`), so the jobs run on real threads
        // whatever the host: under a host reservation the test
        // process holds two (tests/support/pick_jobs.rs).
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_FREE_OFF_PATH")
        .env_remove("LSC_LINK_CACHE")
        .env_remove("LSC_LINK_PATCH")
        .env_remove("LSC_SOURCES_CACHE")
        .env_remove("LSC_CODEC_TREE")
        .env_remove("LSC_LINK_CODECS")
        .env_remove("LSC_CODEC_PER_MODULE")
        .envs(env.iter().copied())
        .arg("check")
        .args(extra)
        .arg("main.lsc");
    if !["quiet", "off", "plain"].contains(&way) {
        command.env("LSC_BUILD_CACHE_LOG", "1");
    }
    match way {
        "verify" => {
            command.env("LSC_CHECK_CACHE", "verify");
        }
        "off" => {
            command.env("LSC_BUILD_CACHE", "off");
        }
        "off-check" => {
            command.env("LSC_CHECK_CACHE", "off");
        }
        // The check end's kept facts made again and compared with each
        // one read back (check_stops.lsc).
        "endverify" => {
            command.env("LSC_CHECK_END_KEPT", "verify");
        }
        _ => {}
    }
    output_of(&mut command)
}

/// What a check printed on standard error itself, without the check
/// cache's log lines.
fn check_printed(output: &Output) -> String {
    let err = text(&output.stderr);
    err.lines().filter(|line| !line.starts_with("lsc check: ")).collect::<Vec<_>>().join("\n")
}

/// The modules a check's log names after `check <word> `.
fn check_logged(output: &Output, word: &str) -> Vec<String> {
    let prefix = format!("lsc check: check {word} ");
    let mut out: Vec<String> = text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| rest.split(':').next().unwrap().to_string())
        .collect();
    out.sort();
    out
}

/// Under `verify`, the line that says how many accessor nodes
/// `moduleLineOf` fell back for, of how many (check_cache.lsc,
/// `checkModuleLineLog`): the two counts and what follows them.
fn fallback_line(output: &Output) -> Option<(u64, u64, String)> {
    text(&output.stderr).lines().find_map(|line| {
        let rest = line
            .strip_prefix("lsc check: ")
            .or_else(|| line.strip_prefix("lsc build: "))?
            .strip_prefix("check cache: moduleLineOf fell back for ")?;
        let (fell, rest) = rest.split_once(" of ")?;
        let (seen, rest) = rest.split_once(" accessor nodes (")?;
        // How many fell back in unslotted sections, then what follows.
        let (unslotted, rest) = rest.split_once(" in unslotted sections")?;
        unslotted.parse::<u64>().ok()?;
        Some((fell.parse().ok()?, seen.parse().ok()?, rest.to_string()))
    })
}

/// A one-module program, which the check cache keys nothing of, still
/// says under `verify` how many of its accessor nodes `moduleLineOf`
/// looked at and fell back for, and only under `verify`: checked
/// (check_source.lsc, `checkSource`) and built (compile.lsc).
#[test]
fn verify_counts_a_one_module_programs_accessor_nodes() {
    let directory = scratch("one-module-fallbacks");
    std::fs::write(
        directory.join("main.lsc"),
        // `log.info`, not a bare `log`: a bare `log(x)` links even a
        // one-file program (modules.lsc, `linksAlone`), which the check
        // cache then keys.
        "struct P:\n  size: int\n\nfn main[log]():\n  sizes = [P(size: 1), P(size: 2)].map(.size)\n  log.info(sizes.length().text())\n",
    )
    .unwrap();
    let verify = check_with(&directory, "verify", &[]);
    assert!(verify.status.success(), "the check failed: {}", text(&verify.stderr));
    let (fell, seen, rest) = fallback_line(&verify).unwrap_or_else(|| {
        panic!("verify did not count a one-module program's accessor nodes: {}", text(&verify.stderr))
    });
    assert_eq!(fell, 0, "a one-module program's accessor nodes fell back: {}", text(&verify.stderr));
    assert!(seen >= 1, "verify looked at no accessor node of `.map(.size)`: {}", text(&verify.stderr));
    assert!(rest.contains("keys nothing"), "the line does not say the cache keyed nothing: {rest}");
    let on = check_with(&directory, "on", &[]);
    assert!(
        !text(&on.stderr).contains("moduleLineOf fell back"),
        "a check outside verify counted moduleLineOf's fallbacks: {}",
        text(&on.stderr)
    );
    let built = build_with(&directory, "verify", &[]);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    let (fell, seen, rest) = fallback_line(&built).unwrap_or_else(|| {
        panic!("verify did not count a one-module build's accessor nodes: {}", text(&built.stderr))
    });
    assert_eq!(fell, 0, "a one-module build's accessor nodes fell back: {}", text(&built.stderr));
    assert!(
        seen >= 1,
        "the build's verify looked at no accessor node of `.map(.size)`: {}",
        text(&built.stderr)
    );
    assert!(rest.contains("keys nothing"), "the build's line does not say the cache keyed nothing: {rest}");
    let built_on = build_with(&directory, "on", &[]);
    assert!(
        !text(&built_on.stderr).contains("moduleLineOf fell back"),
        "a build outside verify counted moduleLineOf's fallbacks: {}",
        text(&built_on.stderr)
    );
}

/// A two-module program checked under `verify` with no store (the build
/// cache off) and one job, which never reaches the check cache's loop
/// (check_cache.lsc, `checkLinkedRootWith`), still says how many of its
/// accessor nodes `moduleLineOf` looked at and fell back for.
#[test]
fn verify_counts_a_check_with_no_store() {
    let directory = scratch("no-store-fallbacks");
    program(&directory);
    let verify =
        check_with_env(&directory, "verify", &[], &[("LSC_BUILD_CACHE", "off"), ("LSC_CHECK_JOBS", "1")]);
    assert!(verify.status.success(), "the check failed: {}", text(&verify.stderr));
    let (_, _, rest) = fallback_line(&verify).unwrap_or_else(|| {
        panic!("verify with no store did not count the accessor nodes: {}", text(&verify.stderr))
    });
    assert!(rest.contains("keys nothing"), "the line does not say the cache keyed nothing: {rest}");
}

/// The program in `directory` checked five ways, with `extra` after
/// `check`: with the check cache, under `verify`, with the build cache
/// off, with the first way's cache and no log, and with a cache of its
/// own and no log. They must end alike and print alike; the last two
/// print exactly what the check without the cache prints.
fn check_step(directory: &Path, extra: &[&str]) -> Step {
    let on = check_with(directory, "on", extra);
    let verify = check_with(directory, "verify", extra);
    let off = check_with(directory, "off", extra);
    let quiet = check_with(directory, "quiet", extra);
    let plain = check_with(directory, "plain", extra);
    let shown = |o: &Output| format!("{:?}\n{}\n{}", o.status.code(), text(&o.stdout), text(&o.stderr));
    for (way, o) in [("on", &on), ("verify", &verify), ("quiet", &quiet), ("plain", &plain)] {
        assert_eq!(o.status.code(), off.status.code(), "{way}: {}\noff: {}", shown(o), shown(&off));
        assert_eq!(text(&o.stdout), text(&off.stdout), "{way} and off printed otherwise");
        assert_eq!(check_printed(o), check_printed(&off), "{way} and off printed otherwise");
    }
    assert_eq!(text(&quiet.stderr), text(&off.stderr), "a check with the cache printed more");
    assert_eq!(text(&plain.stderr), text(&off.stderr), "a check with its own cache printed more");
    assert!(!text(&off.stderr).contains("lsc check: "), "a check without the cache logged: {}", shown(&off));
    // Under `verify` alone, a check that keys its modules says how often
    // `moduleLineOf` fell back (check_cache.lsc, `checkLinkedKept`).
    if text(&verify.stderr).contains(" hits, ") {
        assert!(
            fallback_line(&verify).is_some(),
            "verify did not count moduleLineOf's fallbacks of the nodes it looked at: {}",
            shown(&verify)
        );
    }
    assert!(
        !text(&on.stderr).contains("moduleLineOf fell back"),
        "a check outside verify counted moduleLineOf's fallbacks: {}",
        shown(&on)
    );
    let hits = check_logged(&on, "hit");
    let misses = check_logged(&on, "miss");
    Step { on, verify, hits, misses }
}

/// Fresh and kept-loop checks retain the whole-program diagnostic and
/// expected-type inference in unrelated functions. A real import forces
/// the kept loop; its failure log proves that route ran. Failures and
/// repaired checks each run twice; with the import, the repeated repaired check must replay.
#[test]
fn a_whole_program_error_keeps_expected_type_inference() {
    for imported in [false, true] {
        let directory = scratch(if imported { "whole-diagnostic-imported" } else { "whole-diagnostic" });
        let source = include_str!("errors/expected-type-args-whole-downcast.lsc");
        assert_eq!(source.matches("  log(g(b, xs))").count(), 1, "the import insertion target changed");
        let source = if imported {
            std::fs::create_dir_all(directory.join("a")).unwrap();
            std::fs::write(directory.join("a/a.lsc"), "pub fn value() -> str:\n  \"control\"\n").unwrap();
            format!("import a\n\n{}", source.replace("  log(g(b, xs))", "  log(a.value())\n  log(g(b, xs))"))
        } else {
            source.to_string()
        };
        std::fs::write(directory.join("main.lsc"), source).unwrap();
        for _ in 0..2 {
            let failed = check_step(&directory, &["--dev", "--no-fix"]);
            assert_eq!(failed.on.status.code(), Some(1));
            let error = check_printed(&failed.on);
            assert!(error.contains("`x as Box<U>` cannot tell"), "{error}");
            assert!(!error.contains("expected `Node<"), "{error}");
            if imported {
                assert!(
                    text(&failed.on.stderr).contains("check failed after the loop:"),
                    "{}",
                    text(&failed.on.stderr)
                );
            }
        }
        edit(&directory, "main.lsc", "  (x as Box<U>) is not null\n", "  false\n");
        for warm in [false, true] {
            let repaired = check_step(&directory, &["--dev", "--no-fix"]);
            assert!(repaired.on.status.success(), "{}", check_printed(&repaired.on));
            if imported && warm {
                assert!(!repaired.hits.is_empty(), "no module was replayed");
            }
        }
    }
}

/// `lsc check` keeps each module's check as `lsc build` does: a check
/// with no edit replays every module, and one after an edit in a body
/// checks only that module again.
#[test]
fn a_check_replays_each_unchanged_module() {
    let directory = scratch("check-bodies");
    program(&directory);
    let cold = check_step(&directory, &[]);
    assert!(cold.hits.is_empty(), "a cold check replayed {:?}", cold.hits);
    for module in ["a", "b"] {
        assert!(cold.misses.contains(&module.to_string()), "{module} not checked: {:?}", cold.misses);
    }
    let all = cold.misses.clone();
    // No edit: every module is replayed.
    let again = check_step(&directory, &[]);
    assert!(again.misses.is_empty(), "a check with no edit checked {:?}", again.misses);
    assert_eq!(again.hits, all);
    // A string changed in b.
    edit(&directory, "b/b.lsc", "\"later\"", "\"later on\"");
    let string = check_step(&directory, &[]);
    assert_eq!(string.misses, names(&["b"]));
    let others: Vec<String> = all.iter().filter(|m| *m != "b").cloned().collect();
    assert_eq!(string.hits, others);
    // A statement added in b's first function, which moves the ids of
    // every function after it in b.
    edit(&directory, "b/b.lsc", "  \"hello\"\n", "  first = \"hel\"\n  first + \"lo\"\n");
    let moved = check_step(&directory, &[]);
    assert_eq!(moved.misses, names(&["b"]));
    assert_eq!(moved.hits, others);
    // A callee's parameter type: b reads it, so b is checked again too.
    edit(&directory, "a/a.lsc", "fn scale(n: int in 0..100)", "fn scale(n: int in 0..50)");
    let read = check_step(&directory, &[]);
    for module in ["a", "b"] {
        assert!(read.misses.contains(&module.to_string()), "{module} replayed: {:?}", read.hits);
    }
    // `LSC_CHECK_CACHE=off` checks every module and keeps none; `verify`
    // keeps them.
    assert!(!check_entries(&directory, "verify").is_empty(), "=verify kept no check");
    let off = check_with(&directory, "off-check", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert!(check_logged(&off, "hit").is_empty() && check_logged(&off, "miss").is_empty());
    assert!(check_entries(&directory, "off-check").is_empty(), "=off kept a check");
    assert!(!directory.join("cache-off-check").exists(), "=off made a cache directory");
    assert!(check_entries(&directory, "off").is_empty(), "LSC_BUILD_CACHE=off kept a check");
}

/// A check and a build of the same program keep their modules' checks in
/// the same place under the same keys, so each replays what the other
/// kept.
#[test]
fn a_check_and_a_build_share_kept_checks() {
    let directory = scratch("check-build");
    program(&directory);
    step(&directory);
    let checked = check_step(&directory, &[]);
    assert!(checked.misses.is_empty(), "a check after a build checked {:?}", checked.misses);
    for module in ["a", "b"] {
        assert!(checked.hits.contains(&module.to_string()), "{module} not replayed: {:?}", checked.hits);
    }
    edit(&directory, "b/b.lsc", "\"later\"", "\"later on\"");
    let edited = check_step(&directory, &[]);
    assert_eq!(edited.misses, names(&["b"]));
    let built = step(&directory);
    assert!(built.misses.is_empty(), "a build after a check checked {:?}", built.misses);
    assert!(built.hits.contains(&"b".to_string()), "{:?}", built.hits);
}

/// Each flag the check reads is in D: a library check, a dev check, a
/// check for node and a stamped check each keep their own, and replay
/// them the next time.
#[test]
fn a_check_with_other_flags_keys_its_own() {
    let directory = scratch("check-flags");
    program(&directory);
    check_step(&directory, &[]);
    for flags in [&["--lib"][..], &["--dev"][..], &["--target", "node"][..], &["--stamp", "commit=one"][..]] {
        let first = check_step(&directory, flags);
        assert!(first.on.status.success(), "{flags:?}: {}", text(&first.on.stderr));
        assert!(first.hits.is_empty(), "{flags:?} replayed a plain check's {:?}", first.hits);
        for module in ["a", "b"] {
            assert!(first.misses.contains(&module.to_string()), "{flags:?}: {:?}", first.misses);
        }
        let again = check_step(&directory, flags);
        assert!(again.misses.is_empty(), "{flags:?} checked {:?} again", again.misses);
        assert_eq!(again.hits, first.misses, "{flags:?}");
    }
}

/// A check that warns or fails prints what it prints without the cache,
/// and keeps the check of a module that warns, which prints the same
/// warnings when replayed.
#[test]
fn a_check_that_warns_or_fails_prints_as_without_the_cache() {
    let directory = scratch("check-warns");
    program(&directory);
    check_step(&directory, &[]);
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later()",
        "pub fn spare[clock]() -> int:\n  1\n\npub fn sure() -> int:\n  a.scale(2) ?: 0\n\npub fn tally() -> int:\n  myCount = 4\n  myCount\n\npub fn later()",
    );
    let warned = check_step(&directory, &[]);
    assert!(warned.on.status.success(), "{}", text(&warned.on.stderr));
    let warnings = warning_lines(&check_printed(&warned.on));
    assert_eq!(warnings.len(), 3, "not three warnings: {}", text(&warned.on.stderr));
    edit(&directory, "main.lsc", "\"shown\"", "\"shown again\"");
    let again = check_step(&directory, &[]);
    assert!(again.hits.contains(&"b".to_string()), "b checked again: {:?}", again.misses);
    assert!(again.hits.contains(&"a".to_string()), "{:?}", again.hits);
    assert_eq!(warning_lines(&check_printed(&again.on)), warnings);
    assert!(again.on.status.success(), "{}", text(&again.on.stderr));
    edit(&directory, "b/b.lsc", "  \"later\"\n", "  1 + 41\n");
    let failed = check_step(&directory, &[]);
    assert!(!failed.on.status.success());
    assert!(check_printed(&failed.on).contains("error"), "{}", text(&failed.on.stderr));
    edit(&directory, "b/b.lsc", "  1 + 41\n", "  \"later!\"\n");
    let fixed = check_step(&directory, &[]);
    assert!(fixed.on.status.success(), "{}", text(&fixed.on.stderr));
    assert!(fixed.hits.contains(&"a".to_string()), "{:?}", fixed.hits);
}

/// `a_run_whose_loop_warns_is_kept_and_its_warning_replayed`, by `lsc check`.
#[test]
fn a_check_whose_loop_warns_keeps_its_run() {
    let directory = scratch("check-unquiet");
    program(&directory);
    check_step(&directory, &[]);
    edit(
        &directory,
        "b/b.lsc",
        "pub fn later()",
        "pub fn passes[clock]() -> int:\n  a.scale[clock](3)\n\npub fn later()",
    );
    let warned = check_step(&directory, &[]);
    assert!(warned.on.status.success(), "{}", text(&warned.on.stderr));
    let warnings = warning_lines(&check_printed(&warned.on));
    assert!(!warnings.is_empty(), "no warning: {}", check_printed(&warned.on));
    edit(&directory, "main.lsc", "\"shown\"", "\"shown again\"");
    let again = check_step(&directory, &[]);
    assert!(again.hits.contains(&"b".to_string()), "b checked again: {:?}", again.misses);
    assert!(again.hits.contains(&"a".to_string()), "{:?}", again.hits);
    assert_eq!(warning_lines(&check_printed(&again.on)), warnings);
}

/// A module whose checks write type ids into many of a delta's tables:
/// units and the integer types they make, conversions (`To|` and
/// `NumericConvert|` in `resolved_methods`), a map (the key caches), a
/// field's push (`assignment_roots`, `place_receivers`, `place_types`), a
/// union's test, a closure, and an optional call (`optional_results`).
const C: &str = "unit chicken

pub struct Pen:
  hens: List<int<chicken>>
  name: str

pub fn narrow(n: int) -> int32:
  n.to(int32, saturate)

pub fn wide(n: int<ms>) -> int32<ms>:
  n.to(int32, saturate)

pub fn half(x: float64) -> float32:
  x.to(float32, nearest)

pub fn count(pen: Pen) -> int:
  mut p = pen
  now p.hens.push(2_chicken)
  p.hens.length()

pub fn tally(words: List<str>) -> int:
  mut seen = Map<str, int>()
  for w in words:
    now seen[w] = (seen.get(w) ?: 0).add(1, saturate)
  seen.length()

pub fn size(v: int | str) -> int:
  if v is str: return v.length()
  0

pub fn bumped(xs: List<int>) -> List<int>:
  xs.map(x => x.add(1, saturate))

pub fn given(xs: List<int> | null) -> int:
  xs?.length() ?: 0
";

const MAIN_C: &str = "import a
import b
import c

fn main[log]():
  log(b.greeting())
  log(a.scale(1))
  log(c.narrow(7))
  log(c.wide(3_ms))
  log(c.half(2.5))
  log(c.count(c.Pen(hens: [1_chicken], name: \"pen\")))
  log(c.tally([\"a\", \"b\", \"a\"]))
  log(c.size(\"four\"))
  log(c.bumped([1, 2]).length())
  log(c.given(null))
";

/// `verify` checks each run it checks again from the state it started
/// from with three more types, and replays the run's delta onto that
/// state through the remap of type ids that parallel checking needs
/// (check_cache.lsc, `checkShifted`):
/// the two must write the same delta, so a type id the codec doesn't
/// remap fails the build. Every `step` here runs it; this program puts
/// type ids in more of the delta's tables, cold and after an edit.
#[test]
fn a_run_checked_with_more_types_matches_its_remapped_replay() {
    let directory = scratch("remap");
    program(&directory);
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(directory.join("c/c.lsc"), C).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_C).unwrap();
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    assert!(cold.misses.contains(&"c".to_string()), "c not checked: {:?}", cold.misses);
    edit(&directory, "c/c.lsc", "  0\n", "  -1\n");
    let edited = step(&directory);
    assert!(edited.on.status.success(), "{}", text(&edited.on.stderr));
    assert_eq!(edited.misses, names(&["c"]));
}

/// The program built with the body loop's runs checked as jobs and merged
/// (`LSC_CHECK_JOBS`), under `verify`,
/// which fails where the merged state differs from checking every
/// function: it must end, print and build as a build without any cache,
/// and its log must say how many runs merged. Its first build has no
/// cache.
fn jobs_step(directory: &Path) -> Output {
    let jobs = build_with(directory, "jobs", &[]);
    let off = build_with(directory, "off", &[]);
    let shown = |o: &Output| format!("{:?}\n{}", o.status.code(), text(&o.stderr));
    assert_eq!(jobs.status.code(), off.status.code(), "jobs: {}\noff: {}", shown(&jobs), shown(&off));
    assert_eq!(printed(&jobs), printed(&off), "jobs and off printed otherwise");
    if off.status.success() {
        let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
        assert!(bytes("jobs") == bytes("off"), "jobs gave other bytes: {}", shown(&jobs));
    }
    jobs
}

/// The log's `check jobs: ` line, or "".
fn jobs_line(output: &Output) -> String {
    let err = text(&output.stderr);
    err.lines().find(|line| line.starts_with("lsc build: check jobs: ")).unwrap_or("").to_string()
}

#[test]
fn runs_checked_as_jobs_merge_into_what_checking_every_function_gives() {
    let directory = scratch("jobs");
    program(&directory);
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(directory.join("c/c.lsc"), C).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_C).unwrap();
    let cold = jobs_step(&directory);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let line = jobs_line(&cold);
    assert!(line.contains(" merged, "), "no jobs merged: {line:?}\n{}", text(&cold.stderr));
    // No mark of D(first) yet: the jobs start at the first run.
    assert!(line.contains(" runs from run 0 "), "{line:?}");
    // An edit of one body misses its module's run alone, and the runs
    // after it hit: the pool starts only at a second miss in a row, so
    // this check runs no jobs.
    edit(&directory, "c/c.lsc", "  0\n", "  -1\n");
    let edited = jobs_step(&directory);
    assert!(edited.status.success(), "{}", text(&edited.stderr));
    assert_eq!(jobs_line(&edited), "", "{}", text(&edited.stderr));
    // A new function leaves D(first) as it was: only its module misses, so no jobs.
    let a = directory.join("a/a.lsc");
    let mut source = std::fs::read_to_string(&a).unwrap();
    source.push_str("\npub fn jobsAdded() -> int:\n  1\n");
    std::fs::write(&a, source).unwrap();
    let function = jobs_step(&directory);
    assert!(function.status.success(), "{}", text(&function.stderr));
    assert_eq!(jobs_line(&function), "", "{}", text(&function.stderr));
    // A new struct changes D(first), which has no mark yet, so every run
    // misses and the jobs start at the first.
    let mut source = std::fs::read_to_string(&a).unwrap();
    source.push_str("\npub struct JobsAdded:\n  x: int\n");
    std::fs::write(&a, source).unwrap();
    let added = jobs_step(&directory);
    assert!(added.status.success(), "{}", text(&added.stderr));
    let line = jobs_line(&added);
    let merged = line
        .split_once(" merged, ")
        .and_then(|(before, _)| before.rsplit(' ').next())
        .and_then(|count| count.parse::<usize>().ok())
        .unwrap_or(0);
    assert!(merged > 0, "no job merged: {line:?}\n{}", text(&added.stderr));
    assert!(line.contains(" runs from run 0 "), "{line:?}");
    // A program the check refuses, in a later module, reports the serial
    // loop's error.
    edit(&directory, "c/c.lsc", "  -1\n", "  \"-1\"\n");
    let refused = jobs_step(&directory);
    assert!(!refused.status.success(), "the refused program built");
}

/// The fields of each part of the checker's state that the check cache
/// writes into its keys and entries (compiler/lsc/check_state.lsc and
/// check_cache.lsc), as this test last saw them.
const TYPER_FIELDS: &[&str] = &[
    "program",
    "kept_errors",
    "kept_reads",
    "fallback_hints",
    "rest_lists",
    "optional_results",
    "builtin_names",
    "affine_substitution",
    "sigs",
    "methods",
    "function_name",
    "main_tail",
    "capabilities",
    "bindings",
    "depth",
    "flow",
    "limits",
    "revisions",
    "head_bindings",
    "next_local",
    "ret",
    // Set from `ret` at each function's start (`function`), before any
    // read, as `ret` is: no key, entry or delta needs it.
    "ret_io_error",
    "loops",
    "cond_depth",
    "types",
    // `resolveClosureAliases`' index of `types`: each closure's
    // nodes, the nodes `record` logged since its last read, and whether it
    // is to be built again. All three follow from `types`; an applied
    // entry logs the nodes it types (`csTakeIntTypesLogged`), and
    // `LSC_CHECK_CACHE=verify` checks the index against a rebuild
    // (`closureIndexHolds`). No key, entry or delta needs them.
    "closure_nodes",
    "typed_log",
    "closure_stale",
    "ranges",
    "layers",
    "type_scope",
    "dead_narrowed",
    "generic_tests",
    "marked_method",
    "waiting",
    "overrides",
    "allowed_walrus",
    "head_spine",
    "elif_if",
    "elif_tested",
    "probes",
    "probe_epoch",
    "probe_epochs",
    "own_probes",
    "warnings",
    "proof_errors",
    "overflow_traps",
    "recording",
    "dead_tests",
    "live_tests",
    "loop_tests",
    "open_loops",
    "locals",
    "named",
    "calls",
    "generic_calls",
    "type_bounds",
    "key_requirements",
    "map_requirements",
    "function_calls",
    "seq_borrow",
    "yielded",
    "all_calls",
    "closure_depth",
    "closure_locals",
    "closure_params",
    "closure_task_captures",
    "closure_returns",
    "closure_waits",
    "closure_definitions",
    // The closures `closure_definitions` holds and `closures` does not
    // yet, for `checkInferredClosures`: it follows from those two
    // tables, each applied entry updates it from the ids it applied, and
    // `LSC_CHECK_CACHE=verify` checks it (`untypedClosuresHold`). No key,
    // entry or delta needs it.
    "untyped_closures",
    "closures",
    "capability_passes",
    "capability_masks",
    "capability_checks",
    "capability_sources",
    "explicit_capabilities",
    "held_used",
    "held_via",
    "passed_used",
    "lint_capabilities",
    "passed_unused",
    // `lsc fix`'s dropped errors: written only where
    // `Program.fix` holds, which D(first) keys (check_cache.lsc), and
    // only a build takes the cache (build.lsc, `checkLinkedRootCached`),
    // never `lsc fix`'s checks, so a cached check's is always empty.
    "dropped",
    // Filled only by `checkLibraryAsDependency`, `lsc fix`'s
    // check of a library, through `checkStartAs` with dependency true;
    // the cache's `checkStart` leaves it empty, so no key, entry or delta
    // needs it.
    "type_methods",
    "task_call",
    "task_scopes",
    "task_groups",
    "next_task_scope",
    "task_origins",
    "deferred_wait_errors",
    "started_task",
    "permit_passes",
    "call_permits",
    "sibling_permits",
    "service_init",
    "statement_task",
    // Scratch for the statement being checked: the statement loop writes it before each expression
    // statement's check and restores it after, and typer_loops.lsc compares
    // it only with that statement's id, so a function's check leaves it as
    // it found it (`csFixed`), and no key, entry or delta needs it.
    "each_statement",
    "discard_tail",
    "discard_stmt",
    // Scratch for the value being checked: each entry lives only
    // while its value's check runs, and `refusing_tail` only until the
    // function body's block starts. `fallback_off` is set only on a
    // probe's copy (`tupleLiteral`, `ownFunctionTakes`). So a
    // function's check leaves all three empty or false, and no key, entry
    // or delta needs them. `iteration_first_bound` is set only on
    // a tuple literal's probe copy, beside `fallback_off`, so it is false
    // in every check the cache sees, and nothing needs it either.
    "refusing",
    "refusing_tail",
    "fallback_off",
    "iteration_first_bound",
    // `stdio_write_receiver` is set by `methodCall` for one call's check and
    // restored when it returns (typer_receivers.lsc), so every function's
    // check starts and ends with -1, and no key, entry or delta needs it.
    "stdio_write_receiver",
    // The `uses_` fields are set by the cached check just before `checkEnd`,
    // or by `checkEnd` around its uses walk, and read there or once it
    // returns (check_stops.lsc, `checkUsesKept`; typer.lsc, `checkEnd`),
    // after the body loop: no function's check reads
    // or writes them, so no key, entry or delta holds them.
    "uses_modules",
    "uses_pack",
    "uses_verify",
    "uses_test_differ",
    "uses_from",
    "uses_clean",
    "uses_kept",
    "uses_skipped",
    "uses_walked_again",
    "uses_walked",
    "uses_modules_clean",
    // The module keys' (check_module_keys.lsc), set and read in the same
    // place.
    "uses_mode",
    "uses_full",
    "uses_module_keyed",
    "uses_module_full",
    "uses_module_new",
    "uses_module_lost",
    "uses_own",
    "uses_test_unclean",
    "await_bubbles",
    "waiting_methods",
    "wait_handles",
    "method_ops",
    "resolved_methods",
    "assignment_roots",
    "place_receivers",
    "place_types",
    "method_callees",
    "int_methods",
    "case_types",
    "case_values",
    "accessors",
    "closure_captures",
    "frame_locals",
    "frame_tail",
    "runtime_globals",
    "detached_starts",
    "detached_processes",
    "service_fields",
    "service_call",
    "requirement_call",
    "gpu",
    "gpu_methods",
    "labels_matched",
    "receiver_arg",
    "block_params",
    "block_scopes",
    // Scratch for the `.` items of the block being checked: blocks.lsc
    // pushes a frame as a block's check starts and pops it as it ends
    // (`pushReceiver`, `popReceiver`), so a function's check leaves it
    // empty, and no key, entry or delta needs it. The check cache neither
    // reads nor writes it: `the_check_cache_leaves_the_scratch_fields_out`
    // fails a cache that starts to.
    "receivers",
    // `empty-list-type`'s look ahead (typer_empty_list.lsc): set only in
    // the probe a look makes, which the real check drops, so a function's
    // check leaves them as they began, and no key, entry or delta needs
    // them. The check cache neither reads nor writes them
    // (`the_check_cache_leaves_the_scratch_fields_out`).
    "empty_watch",
    "empty_confirm",
    "empty_uses",
    // Whether a look's error would be dropped: set while a block checks
    // past its first failure, and once a function is kept apart for a
    // capability (typer.lsc; check_cache.lsc's serial sites and
    // `checkJob`). It changes only the help on an error the check then
    // drops, and a cached module is one that passed, so no key, entry or
    // delta needs it.
    "empty_dropped",
    // Scratch for the statement being checked: the block loop
    // writes it before each statement's check, and blocks.lsc compares it
    // only with that statement's id. A value an earlier function left is
    // another function's node id, never equal, so no key, entry or delta
    // needs it. Its help is written
    // with it and read only with it.
    "item_after_block",
    "item_after_help",
    "in_test",
    "test_errors",
    "test_returns",
    "body_waits",
    "undecided_waits",
    "wait_sites",
    // Scratch for the call being checked: the check of a
    // generic interface's method call writes (or removes) the entry for
    // its own node id just before `infer` reads that id, so a value from
    // an earlier check is never read, and no key, entry or delta needs it.
    "call_seeds",
    // A body-check job's notes of the shared entries it read (check_cache.lsc, `checkJob`): on only in a job's own copy of
    // the start, which the merge reads and drops, so the loop's state, its
    // keys and its deltas never hold any.
    "notes",
    // Per-worker and probe accessor-node overlay (typer.lsc, `accessorTyperProgram`;
    // check_cache.lsc, `checkJob`; typer_scope.lsc, `probeCopy`): when `overlay_nodes`
    // is true, accessor rewrites go into `node_overlay`, `name_overlay` and
    // `chain_site_overlay` instead of COW-cloning `Program.nodes` / `Program.names`
    // / `Program.chain_sites`. `checkMerge` replays each job's accessor rewrites onto
    // the main typer's `program` via `CheckJob.accessors`, so the loop's state, its
    // keys and its deltas never hold overlay entries.
    "overlay_nodes",
    "node_overlay",
    "name_overlay",
    "chain_site_overlay",
    // `dispatches` is the function's own, reset as each
    // function starts, as `key_requirements` is; `dispatch_sites` keeps
    // every function's for `implicitCalls`, in each run's delta.
    "dispatches",
    "dispatch_sites",
    // Each change in place of a binding whose declared type
    // holds a type parameter, narrowed by a test, which
    // `genericDowncastChanges` refuses per instance; in each run's delta.
    "generic_changes",
    // Maps each synthetic place-receiver binding id (`placeReceiver`) to its
    // root binding and field path (`FieldPathKey`), for `growAt`,
    // `invalidateAt` and `invalidate` in the check that made it; never read
    // from a cached module entry.
    "place_roots",
    // Lazily built memos populated only when a `Task`-returning `<=` call
    // queries them; callers invalidate through `sig.waits` in `csPutSig`
    // under all modes.
    "declared_waits_built",
    "declared_waits_map",
];
const ENV_FIELDS: &[&str] = &[
    "program",
    "types",
    "kinds",
    // Each type's `TypeInfo.closure`, as `kinds` is each one's kind: a run's
    // replay pushes both beside its types (check_cache.lsc), and a digest
    // holds them through `types`.
    "closure_ids",
    "interned",
    "definitions",
    "definition_at",
    "aliases",
    "interfaces",
    "interface_nodes",
    "implementations",
    "implemented",
    "invariant_params",
    "struct_bounds",
    "iterator_items",
    "derived",
    "services",
    "errors",
    "builtin_errors",
    "field_cache",
    "stored_types",
    "key_types",
    "fitting_keys",
    "seq_types",
    "task_types",
    "storage_types",
    "plain_types",
    "measures",
    "cases",
    // A body-check job's notes of members and cache misses, as the
    // typer's `notes` above.
    "notes",
    // The resident check's log of the types a redone run uses
    // (check_resident.lsc, `Env.residentHit`): on only while a splice
    // checks a run again, off in every run the cache keys or replays.
    "resident_from",
    "resident_next",
    "resident_bad",
    // Program-wide `LSC_WAITS_DECLARED_ONLY` mode flag; digested via
    // `waitsDeclaredOnlyKeyWords(start.env.waits_mode)` in `checkFirstPart`
    // and `checkClosureFacts`.
    "waits_mode",
];
const PROGRAM_FIELDS: &[&str] = &[
    "funcs",
    "nodes",
    "names",
    "more",
    "imports",
    "scopes",
    "aliases",
    "structs",
    "interfaces",
    "services",
    "functions",
    "consts",
    "const_uses",
    "defaults",
    "items",
    "public",
    "runtime_unit",
    // `--target aarch64-none`'s check needs no `main`: the digest's flags
    // hold it (check_cache.lsc, beside `runtime_unit`).
    "bare",
    "packages",
    // The packages `lsc fix` does not write, which a refused method call's
    // help reads: in D, beside each function's package (check_cache.lsc).
    "fix_elsewhere",
    "prod",
    "stamps",
    "target",
    // Beside `target` in the digest (check_cache.lsc), only where it holds:
    // a callable's check (callable.lsc) is of its source with the dispatcher
    // appended, so no kept check of the same file as a page or a library
    // is replayed for it.
    "callable",
    "fix",
    // Beside `fix` in the digest's flags (check_cache.lsc): under
    // `lsc fix --errors-only` a sure encode's `String` test stays a warning.
    "fix_bridge",
    // Beside `fix_bridge` in the digest (check_cache.lsc), only when it holds
    // any: the modules `lsc fix` never writes.
    "fix_kept_modules",
    "set_aside",
    "bodiless_waits",
    "takers",
    "call_labels",
    "reordered",
    "filled_owners",
    "filled_left_out",
    "granted",
    // What each dependency never
    // holds, in D(first) beside `granted` (check_cache.lsc), and each
    // signature's share of it in its digest (check_state.lsc, `csPutSig`).
    "withheld",
    // Printed with the warnings, never read by the check.
    "package_warnings",
    "tests",
    "imported",
    "units",
    "spelling",
    "module_bases",
    "linked_nodes",
    // Where the link's and each
    // later pass's sections past the slots lie, and whose they are. The
    // passes read it (modules.lsc, `slotModuleOf`) to place the nodes they
    // append, which `nodes`, in the digests, shows; the body loop never
    // reads it, so the check cache needs nothing for it.
    "appended_sections",
    // The link's keys and what it wrote after them: the check cache's
    // content reuse reads them only to key a group's reused slot parts
    // (check_digest_reuse.lsc, `checkGroupReuseKey`), and the parts
    // themselves are what the check would work out, which `verify`
    // compares; no run's key or delta holds them.
    "link_keys",
    "link_after",
    // The link's closure keys and the ids its cross-slot writes reached:
    // the check cache reads them only to key a group's slot parts across
    // programs (check_digest_reuse.lsc, `checkDigestAcrossGroupKey`), and
    // the parts are what the check would work out, which the sample, the
    // count mode and `verify` compare; no run's key or delta holds them.
    "link_across",
    "link_cross_ids",
    // Read only by the JS source map (js_map.lsc), never by the check, so
    // the check cache needs nothing for it.
    "codec_functions",
    // Read only to name the file in a refusal of a capability the target
    // lacks (targets.lsc, `pageFileAt`). A refusal is an error, and
    // entries are stored only after the whole check succeeds, so no stored
    // entry contains this refusal's file location: whether a run is
    // refused hangs on `target` alone.
    "files",
    "file_starts",
    // The test files whose unproven sums
    // trap, and their names, which the trap's stop lines hold; the
    // digest's flags hold both where there are any (`checkFirstPart`,
    // "trap files"), so a trapping check never stands for a prod build's.
    "trap_files",
    // A prod build's test files, whose overflow errors take one more help
    // line; the digest's flags hold them where there are any
    // (`checkFirstPart`, "prod test files").
    "prod_test_files",
    // The test-only `--plant-prover-bug` (checked_bounds.lsc), whose
    // checker takes what it cannot prove as proven; the digest's flags
    // hold it where it is set (`checkFirstPart`, "plant proofs"), and so do
    // a closure job's program facts (check_closure.lsc, `checkClosureFacts`),
    // so a planted check never stands for a plain one.
    "plant_proofs",
    // Read only by `validateBounds`, which `checkStart` runs
    // on every build before the cache is consulted, so the check cache
    // needs nothing for it.
    "codec_types",
    // Where an error the check finds on a
    // line a model's rule derives is reported (typer.lsc,
    // `codecOriginPlaced`). It is read only to place an error, and entries
    // are stored only after the whole check succeeds, so no stored entry
    // holds one; the rules it records are nodes of the program, which the
    // digests hold, so the check cache needs nothing for it.
    "codec_origins",
    // The notes of `() =>` and a block's `=>`:
    // the check never reads them, only the build's warnings and `lsc fix`
    // do, and every build parses again and finds them, so the check cache
    // needs nothing for them.
    "arrows",
    // Computed constants: always true since
    // U4, and read only by the checked codec, so the check cache needs
    // nothing for it.
    "computed_const",
    // `--grant`: the typer holds
    // them against `main`'s list, and the digest's flags hold each one
    // (`checkFirstPart`).
    "launch_grants",
    // The functions `--reached-only` leaves out (reach.lsc, `withoutFunctions`
    // and `reachedLiveChecked`). It is filled in only after the check, by
    // the cut, and read only by the lowering cache's G (lower_cache.lsc,
    // `globalDigest`), never by the check, so the check cache needs nothing
    // for it.
    "reach_dropped",
    // An index of `nodes` by line (blocks.lsc, `ChainSites`), which the
    // typer builds from them as it starts (`checkStartAs`) and which
    // `accessorProgram` keeps up as replays rewrite nodes: it adds no
    // state of its own, and a missing wait's help reads the same with it
    // or without it, so the check cache needs nothing for it.
    "chain_sites",
    // Whether the program makes an `env.with` (lower_io.lsc,
    // `envValues`), which the typer sets from `nodes` as it starts
    // (`checkStartAs`); the digest's flags hold it where it is true
    // (`checkFirstPart`, "env values").
    "env_values",
    // Each module's name prefix, which names its
    // node region in a kept entry (`nodeRegionsOf`, `csPutRegions`), so a
    // later check matches a moved module's region by name; the typer
    // reads none of it, and every prefix is the linked names' too, which
    // a module's content holds.
    "module_prefixes",
    // Each module's first line: the typer reads it only to name an
    // accessor's parameter by its `.name`'s line within the module
    // (cases.lsc, `accessorParam`), and a module's content holds that
    // line for each `.name` node (check_cache.lsc, `csPutOwnNode`, tag 16).
    "module_lines",
    // Each module's tag: the typer reads it only to name an accessor's
    // parameter and a spread helper (cases.lsc, `accessorParam`;
    // typer_spreads.lsc, `spreadHelperName`), and a module's content holds
    // those names as written.
    "module_ids",
];
const NODE_FIELDS: &[&str] = &["kind", "line", "col", "text", "value", "data", "kids"];

/// The names of `struct <name>:`'s fields in `source`, in order.
fn struct_fields(source: &str, name: &str) -> Vec<String> {
    let head = format!("struct {name}:");
    // lexer.lsc's `Diagnostic` is an error struct.
    let error_head = format!("error {head}");
    let mut out = Vec::new();
    let mut inside = false;
    // A docstring's bare lines are prose, never fields.
    let source = docstrings::blank_docstrings(source);
    for line in source.lines() {
        if line == head || line == error_head {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        let Some(rest) = line.strip_prefix("  ") else {
            continue;
        };
        // A field that changes in place is `mut name: T`.
        let rest = rest.strip_prefix("mut ").unwrap_or(rest);
        let Some((field, _)) = rest.split_once(": ") else {
            continue;
        };
        let mut chars = field.chars();
        let starts = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c == '_');
        if starts && chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push(field.to_string());
        }
    }
    out
}

/// The structs inside the checker's state that compiler/lsc/check_state.lsc
/// encodes and decodes as struct literals (its `csPut*` and `csTake*`
/// pairs, and the structs inside those): every struct it builds but its own
/// `CsCtx` and `CheckLayout`, each with its file and its fields. A decoder builds a full struct literal, so a new field
/// without a default fails to compile; one with a default would decode as
/// that default on a cache hit, where a fresh check holds the real value,
/// and only `LSC_CHECK_CACHE=verify` would see it. So each is held here as
/// `Typer`'s fields are.
const NESTED: &[(&str, &str, &[&str])] = &[
    (
        "compiler/lsc/typer_data.lsc",
        "Binding",
        &["name", "id", "ty", "mutable", "mut_value", "declared_text", "depth", "node"],
    ),
    ("compiler/lsc/range.lsc", "Bound", &["negative", "magnitude", "infinite"]),
    ("compiler/lsc/typer_data.lsc", "CallInstance", &["name", "args"]),
    ("compiler/lsc/typer_data.lsc", "CallSite", &["caller", "call", "route"]),
    ("compiler/lsc/typer.lsc", "ClosureDefinition", &["params", "body", "bindings", "depth", "flow"]),
    ("compiler/lsc/typer.lsc", "ClosureInfo", &["params", "param_types", "result", "captures", "waits"]),
    ("compiler/lsc/types.lsc", "Declared", &["ty", "range", "text"]),
    (
        "compiler/lsc/lexer.lsc",
        "Diagnostic",
        // `note`, `note_line` and `note_col` need no place in the cache:
        // only the declared-names join in `checkEnd` sets them
        // (declared_names.lsc), on an error, which no run keeps.
        &[
            "line",
            "col",
            "message",
            "also",
            "code",
            "first_line",
            "first_col",
            "note",
            "note_line",
            "note_col",
        ],
    ),
    ("compiler/lsc/typer_downcasts.lsc", "Dispatch", &["receiver", "method", "route"]),
    ("compiler/lsc/typer_downcasts.lsc", "DispatchSite", &["function", "dispatch"]),
    ("compiler/lsc/types.lsc", "FieldInfo", &["name", "declared", "mutable"]),
    (
        "compiler/lsc/typer_data.lsc",
        "Flow",
        &[
            "live",
            "ranges",
            "narrowed",
            "locals",
            "consumed",
            "waited",
            "task_owners",
            "bounds",
            "ended",
            "lengths",
            "field_lengths",
            "detached",
            "fields",
            "relations",
            "handled",
            "held",
        ],
    ),
    ("compiler/lsc/typer_data.lsc", "GenericCall", &["caller", "call"]),
    (
        "compiler/lsc/typer_downcasts.lsc",
        "GenericChange",
        &["function", "name", "declared", "narrowed", "at"],
    ),
    (
        "compiler/lsc/typer_downcasts.lsc",
        "GenericTest",
        &["function", "subject", "target", "ranged", "test", "code", "at", "narrows"],
    ),
    ("compiler/lsc/runtime_check.lsc", "GlobalFirst", &["used", "line", "col"]),
    ("compiler/lsc/typer_sites.lsc", "HeldCaps", &["fid", "held", "used", "via"]),
    (
        "compiler/lsc/typer_data.lsc",
        "IndexFact",
        &["list", "list_path", "list_indices", "local", "constant", "inclusive"],
    ),
    ("compiler/lsc/typer_data.lsc", "ListTarget", &["root", "path", "indices"]),
    ("compiler/lsc/typer_data.lsc", "KeyRequirement", &["ty", "line", "col"]),
    ("compiler/lsc/typer_data.lsc", "LocalInfo", &["name", "node", "declared"]),
    ("compiler/lsc/range.lsc", "RangeSet", &["pieces"]),
    (
        "compiler/lsc/typer_data.lsc",
        "Sig",
        &[
            "name",
            "line",
            "col",
            "type_params",
            "params",
            "names",
            "mutables",
            "ret",
            "capabilities",
            "gpu",
            "rest",
            "defaults",
            "bounds",
            "withheld",
            // Serialized by `csPutSig` in all modes (including `"off"`, where `waitExpr` reads `sig.waits` on `Task`-returning callees).
            "waits",
        ],
    ),
    (
        "compiler/lsc/types.lsc",
        "TypeInfo",
        &["kind", "name", "signed", "bits", "parts", "is_error", "closure", "text", "params", "unit"],
    ),
    ("compiler/lsc/typer_data.lsc", "UndecidedWait", &["id", "callee", "no_value", "waited"]),
    // The structs inside those, which their decoders build as literals too.
    ("compiler/lsc/range.lsc", "Piece", &["lo", "hi"]),
    ("compiler/lsc/typer_data.lsc", "FieldFact", &["root", "path", "range"]),
    ("compiler/lsc/typer_data.lsc", "Relation", &["less", "more", "strict"]),
    ("compiler/lsc/typer_data.lsc", "EndedFact", &["fact", "changed", "at_line", "at_col", "line"]),
    ("compiler/lsc/typer.lsc", "Capture", &["name", "declared"]),
    ("compiler/lsc/runtime_check.lsc", "GlobalUse", &["form", "ty", "count", "initial", "align"]),
];

/// The checker's fields that the check cache leaves out because each
/// check sets them up afresh (see `TYPER_FIELDS`), and that a cached
/// module therefore never carries.
const UNCACHED_TYPER_FIELDS: &[&str] =
    &["receivers", "empty_watch", "empty_confirm", "empty_uses", "place_roots"];

/// The check cache (compiler/lsc/check_state.lsc and
/// check_cache.lsc) reads and writes none of `UNCACHED_TYPER_FIELDS`, so
/// a change that starts to read one from a kept module, where it would be
/// stale or missing, fails here until it writes the field into the
/// cache's keys and entries and takes it off that list.
#[test]
fn the_check_cache_leaves_the_scratch_fields_out() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in ["compiler/lsc/check_state.lsc", "compiler/lsc/check_cache.lsc"] {
        let source = std::fs::read_to_string(root.join(file)).unwrap();
        for field in UNCACHED_TYPER_FIELDS {
            assert!(TYPER_FIELDS.contains(field), "{field} is no field of `TYPER_FIELDS`");
            let access = format!(".{field}");
            let used = source.match_indices(&access).any(|(at, _)| {
                let next = source[at + access.len()..].chars().next();
                !matches!(next, Some(c) if c.is_alphanumeric() || c == '_')
            });
            assert!(
                !used,
                "{file} reads or writes `{access}`: cache it, and take it off UNCACHED_TYPER_FIELDS"
            );
        }
    }
}

/// A field added to the checker's state, or removed, fails here until the
/// check cache handles it: a value the check reads that no key holds
/// would let a kept check replay where checking again would differ, and
/// nothing else would say so (Program's `target` and `const_uses` came
/// in that way, from main, after the cache was written).
#[test]
fn the_cache_knows_each_field_of_the_checker_state() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let parts: [(&str, &str, &[&str]); 4] = [
        ("compiler/lsc/typer.lsc", "Typer", TYPER_FIELDS),
        ("compiler/lsc/types.lsc", "Env", ENV_FIELDS),
        ("compiler/lsc/parser.lsc", "Program", PROGRAM_FIELDS),
        ("compiler/lsc/parser.lsc", "Node", NODE_FIELDS),
    ];
    for &(file, name, known) in parts.iter().chain(NESTED) {
        let source = std::fs::read_to_string(root.join(file)).unwrap();
        let fields = struct_fields(&source, name);
        assert!(!fields.is_empty(), "no `struct {name}:` with fields in {file}");
        let added: Vec<&String> = fields.iter().filter(|f| !known.contains(&f.as_str())).collect();
        let removed: Vec<&&str> = known.iter().filter(|k| !fields.iter().any(|f| f == *k)).collect();
        assert!(
            added.is_empty() && removed.is_empty(),
            "{name} ({file}) gained {added:?} and lost {removed:?}: write each new field into the check \
             cache where the check reads or writes it (D(first), a module's content, or a run's delta, \
             in compiler/lsc/check_state.lsc and check_cache.lsc), or say in this test why it needs \
             none, then update {} here",
            if NESTED.iter().any(|(_, n, _)| *n == name) {
                format!("{name}'s row of NESTED")
            } else {
                format!("{}_FIELDS", name.to_uppercase())
            }
        );
    }
}

/// Three modules for the check end's kept facts (check_stops.lsc): `relay` in `mid` calls
/// `poke` on what `low.helper` returns, so the function its unit names as
/// a callee (`Plain.poke` or `Spawner.poke`) is set by `helper`'s return
/// type, in another module; the root takes a `mut` parameter's field around
/// a call of `relay`.
const STOPS_LOW: &str = "pub struct Plain:
  n: int

  fn poke(self) -> int:
    self.n

pub struct Spawner:
  n: int

  fn poke(self) -> int:
    self.n.add(1, saturate)

pub fn helper() -> Plain:
  Plain(n: 1)
";

const STOPS_MID: &str = "import low

pub fn relay() -> int:
  h = low.helper()
  h.poke()
";

const STOPS_MAIN: &str = "import mid

struct Inner:
  n: int

struct Holder:
  inner: Inner

fn bump(mut p: Holder):
  mut taken = p.inner
  now taken.n = mid.relay()
  now p.inner = taken

fn main[log]():
  mut h = Holder(inner: Inner(n: 0))
  bump(mut h)
  log(h.inner.n)
";

#[test]
fn a_callee_modules_return_type_change_misses_the_check_ends_kept_facts() {
    let directory = scratch("stops");
    stops_program(&directory);
    let ends = |s: &Step| logged(&s.on, "end-miss");
    let cold = step_ways(&directory, "on", "endverify", &[]);
    for module in ["low", "mid"] {
        assert!(
            ends(&cold).contains(&module.to_string()),
            "a cold build read {module}'s back: {:?}",
            ends(&cold)
        );
    }
    let warm = step_ways(&directory, "on", "endverify", &[]);
    assert!(ends(&warm).is_empty(), "a build of the same sources missed {:?}", ends(&warm));
    // Only `low`'s text changes, and `mid`'s check with it: `relay`'s
    // unit now names `Spawner.poke`. `endverify` makes every function's
    // facts again and refuses a kept one that differs.
    edit(
        &directory,
        "low/low.lsc",
        "pub fn helper() -> Plain:\n  Plain(n: 1)",
        "pub fn helper() -> Spawner:\n  Spawner(n: 1)",
    );
    let changed = step_ways(&directory, "on", "endverify", &[]);
    for module in ["low", "mid"] {
        assert!(
            ends(&changed).contains(&module.to_string()),
            "{module} kept its end facts: {:?}",
            ends(&changed)
        );
    }
    // Back as it was: each module's facts are those of the first build,
    // read back under their first keys.
    edit(
        &directory,
        "low/low.lsc",
        "pub fn helper() -> Spawner:\n  Spawner(n: 1)",
        "pub fn helper() -> Plain:\n  Plain(n: 1)",
    );
    let back = step_ways(&directory, "on", "endverify", &[]);
    assert!(ends(&back).is_empty(), "the first sources again missed {:?}", ends(&back));
    // Under `LSC_CHECK_CACHE=verify` as well.
    step(&directory);
}

/// The stops program of
/// `a_callee_modules_return_type_change_misses_the_check_ends_kept_facts`,
/// written to `directory`.
fn stops_program(directory: &Path) {
    std::fs::create_dir_all(directory.join("low")).unwrap();
    std::fs::create_dir_all(directory.join("mid")).unwrap();
    std::fs::write(directory.join("low/low.lsc"), STOPS_LOW).unwrap();
    std::fs::write(directory.join("mid/mid.lsc"), STOPS_MID).unwrap();
    std::fs::write(directory.join("main.lsc"), STOPS_MAIN).unwrap();
}

/// A build of the stops program with `LSC_CHECK_END_KEPT` set to `mode`,
/// in the cache of the `on` way, and `test_verify` as
/// `LSC_TEST_CHECK_VERIFY` where it is not "".
fn stops_build(directory: &Path, mode: &str, test_verify: &str) -> Output {
    stops_build_with(directory, mode, test_verify, &[])
}

/// `stops_build`, with `env` on top.
fn stops_build_with(directory: &Path, mode: &str, test_verify: &str, env: &[(&str, &str)]) -> Output {
    std::fs::create_dir_all(directory.join("out-mode")).unwrap();
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache-on"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_END_KEPT", mode)
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .args(["build", "main.lsc", "-o", "out-mode/out"]);
    command.env_remove("LSC_CHECK_MERGE_DECODE");
    command.env_remove("LSC_CHECK_CLOSURE_SAMPLE");
    command.env_remove("LSC_TEST_CHECK_FRESH_MS");
    command.env_remove("LSC_TEST_CHECK_CUTOFF_MS");
    if !test_verify.is_empty() {
        command.env("LSC_TEST_CHECK_VERIFY", test_verify);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    output_of(&mut command)
}

/// `LSC_CHECK_END_KEPT` as the other cache modes are: a misspelt value is
/// refused by `lsc build` and `lsc check`; `off` neither reads nor keeps the
/// check end's facts; and under `verify` a kept fact that differs from
/// making it again fails the build (`LSC_TEST_CHECK_VERIFY=end:<module>`).
#[test]
fn the_check_ends_switch_is_refused_misspelt_keeps_nothing_off_and_refuses_a_differing_fact() {
    let directory = scratch("stops-switch");
    stops_program(&directory);
    for command_word in ["build", "check"] {
        let mut command = lsc_command();
        // Relocation on, as these tests check it, whatever lsc's default.
        command.env("LSC_CHECK_RELOCATE", "on");
        command
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache-verfy"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_CHECK_CACHE")
            .env("LSC_CHECK_END_KEPT", "verfy")
            .arg(command_word)
            .arg("main.lsc");
        if command_word == "build" {
            command.args(["-o", "out-verfy"]);
        }
        let output = output_of(&mut command);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "{command_word}: {err}");
        assert!(
            err.contains(
                "error: LSC_CHECK_END_KEPT=verfy is not a mode of lsc's kept check end: write off, verify or on, or leave it unset for on"
            ),
            "{command_word}: {err}"
        );
    }
    assert!(!directory.join("out-verfy").exists(), "a refused build wrote its output");
    // `off`: no read, no keep, no log of either.
    let off = stops_build(&directory, "off", "");
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert!(!text(&off.stderr).contains("check end facts"), "off kept or read: {}", text(&off.stderr));
    assert!(logged(&off, "end-miss").is_empty(), "off logged misses: {}", text(&off.stderr));
    // So an `on` build after it, the run cache's checks all kept, reads no
    // end facts back: `off` kept none.
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
    let on = stops_build(&directory, "on", "");
    assert!(on.status.success(), "{}", text(&on.stderr));
    for module in ["low", "mid"] {
        assert!(
            logged(&on, "hit").contains(&module.to_string()),
            "{module}'s check missed: {}",
            text(&on.stderr)
        );
        assert!(
            logged(&on, "end-miss").contains(&module.to_string()),
            "{module}'s end facts read back after off: {}",
            text(&on.stderr)
        );
    }
    // `verify` with `mid`'s kept facts changed: the build fails, naming one.
    edit(&directory, "main.lsc", "fn spare() -> int:\n  1\n", "fn spare() -> int:\n  2\n");
    let refused = stops_build(&directory, "verify", "end:mid");
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "a differing kept fact passed: {err}");
    assert!(
        err.contains("the kept end facts of `") && err.contains("` differ from making them again"),
        "{err}"
    );
    // And without the change, `verify` passes on the same cache.
    let passed = stops_build(&directory, "verify", "");
    assert!(passed.status.success(), "{}", text(&passed.stderr));
}

/// A block function of `low` that `mid` calls: each call becomes a copy of
/// its body in `mid`'s appended section (inline.lsc), so an edit of the
/// body alone, with `low`'s signatures as they were, changes `mid`'s units
/// (a callee of the copy) through the section digest of its key
/// (check_stops.lsc, `checkStopsSections`), not through its runs' keys.
const BLOCKS_LOW: &str = "pub fn first(n: int) -> int:
  n.add(1, saturate)

pub fn second(n: int) -> int:
  n.add(2, saturate)

pub fn twice(n: int, body: (int) -> unit):
  body(first(n))
  body(n)
";

const BLOCKS_MID: &str = "import low

pub fn relay() -> int:
  let total = 0
  low.twice(1): x =>
    now total = total.add(x, saturate)
  total
";

/// `lsc check` of the blocks program three ways (with the cache, with its
/// end facts verified, and with no cache): they must end and print alike.
/// The `on` way's check.
fn blocks_step(directory: &Path) -> Output {
    let on = check_with(directory, "on", &[]);
    let endverify = check_with(directory, "endverify", &[]);
    let verify = check_with(directory, "verify", &[]);
    let off = check_with(directory, "off", &[]);
    let shown = |o: &Output| format!("{:?}\n{}", o.status.code(), text(&o.stderr));
    for (name, way) in [("on", &on), ("endverify", &endverify), ("verify", &verify)] {
        assert_eq!(way.status.code(), off.status.code(), "{name}: {}\noff: {}", shown(way), shown(&off));
        assert_eq!(check_printed(way), check_printed(&off), "{name} and off printed otherwise");
    }
    on
}

#[test]
fn a_block_body_edit_in_another_module_misses_the_check_ends_kept_facts() {
    let directory = scratch("stops-blocks");
    std::fs::create_dir_all(directory.join("low")).unwrap();
    std::fs::create_dir_all(directory.join("mid")).unwrap();
    std::fs::write(directory.join("low/low.lsc"), BLOCKS_LOW).unwrap();
    std::fs::write(directory.join("mid/mid.lsc"), BLOCKS_MID).unwrap();
    std::fs::write(directory.join("main.lsc"), STOPS_MAIN).unwrap();
    let ends = |o: &Output| check_logged(o, "end-miss");
    let cold = blocks_step(&directory);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert!(ends(&cold).contains(&"mid".to_string()), "a cold check read mid's back: {}", text(&cold.stderr));
    let warm = blocks_step(&directory);
    assert!(ends(&warm).is_empty(), "a check of the same sources missed {:?}", ends(&warm));
    // The block's body calls `second` in place of `first`: `low`'s
    // signatures are as they were, and `mid`'s copy of the body names
    // another callee, so `mid`'s end facts miss.
    edit(&directory, "low/low.lsc", "  body(first(n))\n", "  body(second(n))\n");
    let changed = blocks_step(&directory);
    // `mid`'s own check is kept: only the section digest moves its key.
    assert!(
        check_logged(&changed, "hit").contains(&"mid".to_string()),
        "mid's check missed: {}",
        text(&changed.stderr)
    );
    assert!(ends(&changed).contains(&"mid".to_string()), "mid kept its end facts: {}", text(&changed.stderr));
}

/// How many modules the `check end facts` line of a build says it kept.
fn end_kept_count(output: &Output) -> usize {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find(|line| line.starts_with("lsc build: check end facts: "))
        .unwrap_or_else(|| panic!("no check end facts line: {err}"));
    let after = line.split(" modules read back, ").nth(1).unwrap();
    after.split(' ').next().unwrap().parse().unwrap()
}

/// The program of `a_module_kept_without_units_is_kept_again_with_them`:
/// `low`, the last module the loop checks, holds `bump`, whose field take
/// the test turns on and off, so `main.lsc` and `mid`, checked before it,
/// keep their run keys.
const UNITS_LOW_PLAIN: &str = "pub struct Inner:
  n: int

pub struct Holder:
  inner: Inner

pub fn bump(mut p: Holder):
  now p.inner = Inner(n: p.inner.n.add(1, saturate))
";

const UNITS_LOW_TAKING: &str = "pub struct Inner:
  n: int

pub struct Holder:
  inner: Inner

pub fn bump(mut p: Holder):
  mut taken = p.inner
  now taken.n = taken.n.add(1, saturate)
  now p.inner = taken
";

const UNITS_MID: &str = "pub fn relay() -> int:
  41

pub fn spare() -> int:
  2
";

const UNITS_MAIN: &str = "import low
import mid

fn main[log]():
  mut h = low.Holder(inner: low.Inner(n: mid.relay()))
  low.bump(mut h)
  log(h.inner.n)
";

/// A module read back whose kept facts hold no units, as a program in which
/// no `mut` parameter's field is taken keeps them, is kept again once a
/// check needs and makes its units (check_stops.lsc, `checkStopsKept`):
/// the next check reads them back and keeps it no more.
#[test]
fn a_module_kept_without_units_is_kept_again_with_them() {
    let directory = scratch("stops-units");
    std::fs::create_dir_all(directory.join("low")).unwrap();
    std::fs::create_dir_all(directory.join("mid")).unwrap();
    std::fs::write(directory.join("low/low.lsc"), UNITS_LOW_PLAIN).unwrap();
    std::fs::write(directory.join("mid/mid.lsc"), UNITS_MID).unwrap();
    std::fs::write(directory.join("main.lsc"), UNITS_MAIN).unwrap();
    let ends = |s: &Step| logged(&s.on, "end-miss");
    let earlier = ["main.lsc", "mid"];
    // No field is taken: every module is kept, without units.
    let first = step_ways(&directory, "on", "endverify", &[]);
    assert!(ends(&first).contains(&"mid".to_string()), "{}", text(&first.on.stderr));
    // `bump` takes a field: `main.lsc` and `mid` are read back, their units
    // made and kept again with them, beside `low`'s own miss.
    std::fs::write(directory.join("low/low.lsc"), UNITS_LOW_TAKING).unwrap();
    let second = step_ways(&directory, "on", "endverify", &[]);
    assert!(ends(&second).contains(&"low".to_string()), "{}", text(&second.on.stderr));
    for module in earlier {
        assert!(!ends(&second).contains(&module.to_string()), "{module} missed: {}", text(&second.on.stderr));
    }
    assert_eq!(end_kept_count(&second.on), ends(&second).len() + 2, "{}", text(&second.on.stderr));
    // Another edit of `low` alone: the others are read back with their
    // units, and only `low`'s facts are kept.
    edit(&directory, "low/low.lsc", "add(1, saturate)\n  now p.inner", "add(2, saturate)\n  now p.inner");
    let third = step_ways(&directory, "on", "endverify", &[]);
    for module in earlier {
        assert!(!ends(&third).contains(&module.to_string()), "{module} missed: {}", text(&third.on.stderr));
    }
    assert_eq!(end_kept_count(&third.on), ends(&third).len(), "{}", text(&third.on.stderr));
    // The facts the `on` cache kept again, read back and compared with
    // making them again: the check end verified in that cache (which
    // `LSC_CHECK_END_KEPT=verify` keeps from the kept executable).
    let checked = build_with(&directory, "endverify@on", &[]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let line = text(&checked.stderr);
    assert!(line.contains("executables not used: LSC_CHECK_END_KEPT=verify"), "{line}");
    assert!(line.contains("check end facts: 3 modules read back"), "{line}");
    // And under `LSC_CHECK_CACHE=verify`.
    step(&directory);
}

/// Whether a build's log says it served a kept executable.
fn executable_hit(output: &Output) -> bool {
    text(&output.stderr).lines().any(|line| line.starts_with("lsc build: cache hit"))
}

/// `LSC_CHECK_END_KEPT` other than `on` keeps a build's executables out of
/// the build cache, as `LSC_CHECK_CACHE=off` does: neither served for
/// sources kept before, nor stored for new ones (build_cache.lsc), so the
/// switch reaches a build of unchanged sources.
#[test]
fn the_check_ends_switch_keeps_executables_out_of_the_build_cache() {
    let directory = scratch("stops-executables");
    stops_program(&directory);
    let first = stops_build(&directory, "on", "");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let again = stops_build(&directory, "on", "");
    assert!(executable_hit(&again), "the same sources were not served: {}", text(&again.stderr));
    for mode in ["off", "verify"] {
        let kept = stops_build(&directory, mode, "");
        let err = text(&kept.stderr);
        assert!(kept.status.success(), "{mode}: {err}");
        assert!(err.contains(&format!("executables not used: LSC_CHECK_END_KEPT={mode}")), "{mode}: {err}");
        assert!(!executable_hit(&kept), "{mode} served a kept executable: {err}");
    }
    // New sources built under each mode: an `on` build of them after it
    // finds no executable, so the mode stored none.
    for (mode, value) in [("off", "1"), ("verify", "2")] {
        edit(&directory, "main.lsc", "Inner(n: 0)", &format!("Inner(n: {value})"));
        let built = stops_build(&directory, mode, "");
        assert!(built.status.success(), "{mode}: {}", text(&built.stderr));
        let on = stops_build(&directory, "on", "");
        assert!(on.status.success(), "{}", text(&on.stderr));
        assert!(!executable_hit(&on), "{mode} stored an executable: {}", text(&on.stderr));
        edit(&directory, "main.lsc", &format!("Inner(n: {value})"), "Inner(n: 0)");
    }
}

/// `LSC_CHECK_MERGE_DECODE=twice`, the kill switch of a merge's one
/// decode, keeps a build's executables out of the build cache, as
/// `LSC_CHECK_END_KEPT` does: one kept by a build under `once` is not
/// served, and a build under `twice` stores none, so the switch reaches a
/// build of unchanged sources. Both give the same bytes.
#[test]
fn the_merge_decode_switch_keeps_executables_out_of_the_build_cache() {
    let directory = scratch("merge-decode-executables");
    stops_program(&directory);
    let first = stops_build(&directory, "on", "");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let want = std::fs::read(directory.join("out-mode/out")).unwrap();
    let again = stops_build(&directory, "on", "");
    assert!(executable_hit(&again), "the same sources were not served: {}", text(&again.stderr));
    let twice = [("LSC_CHECK_MERGE_DECODE", "twice")];
    let kept = stops_build_with(&directory, "on", "", &twice);
    let err = text(&kept.stderr);
    assert!(kept.status.success(), "{err}");
    assert!(err.contains("executables not used: LSC_CHECK_MERGE_DECODE=twice"), "{err}");
    assert!(!executable_hit(&kept), "twice served a kept executable: {err}");
    assert!(std::fs::read(directory.join("out-mode/out")).unwrap() == want, "twice gave other bytes: {err}");
    // New sources built under `twice`: an `once` build of them after it
    // finds no executable, so `twice` stored none.
    edit(&directory, "main.lsc", "Inner(n: 0)", "Inner(n: 3)");
    let built = stops_build_with(&directory, "on", "", &twice);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let once = stops_build(&directory, "on", "");
    assert!(once.status.success(), "{}", text(&once.stderr));
    assert!(!executable_hit(&once), "twice stored an executable: {}", text(&once.stderr));
}

/// `LSC_CHECK_CLOSURE_SAMPLE=all`, the kill switch of the closure sample's
/// budget and cap, keeps kept executables out of the build, as they were
/// built under `bounded`, and stores none: the same bytes either way.
#[test]
fn the_closure_sample_switch_keeps_executables_out_of_the_build_cache() {
    let directory = scratch("closure-sample-executables");
    stops_program(&directory);
    let first = stops_build(&directory, "on", "");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let want = std::fs::read(directory.join("out-mode/out")).unwrap();
    let again = stops_build(&directory, "on", "");
    assert!(executable_hit(&again), "the same sources were not served: {}", text(&again.stderr));
    let all = [("LSC_CHECK_CLOSURE_SAMPLE", "all")];
    let kept = stops_build_with(&directory, "on", "", &all);
    let err = text(&kept.stderr);
    assert!(kept.status.success(), "{err}");
    assert!(err.contains("executables not used: LSC_CHECK_CLOSURE_SAMPLE=all"), "{err}");
    assert!(!executable_hit(&kept), "all served a kept executable: {err}");
    assert!(std::fs::read(directory.join("out-mode/out")).unwrap() == want, "all gave other bytes: {err}");
    // New sources built under `all`: a `bounded` build of them after it
    // finds no executable, so `all` stored none.
    edit(&directory, "main.lsc", "Inner(n: 0)", "Inner(n: 3)");
    let built = stops_build_with(&directory, "on", "", &all);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let bounded = stops_build(&directory, "on", "");
    assert!(bounded.status.success(), "{}", text(&bounded.stderr));
    assert!(!executable_hit(&bounded), "all stored an executable: {}", text(&bounded.stderr));
}

/// The check's own log lines that say where its start went (`check start:
/// ...`), after `prefix` (`lsc build: ` or `lsc check: `).
fn start_logged(output: &Output, prefix: &str) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .filter(|rest| rest.starts_with("check start: "))
        .map(str::to_string)
        .collect()
}

/// `lsc build` asks the check to leave its start for the build's
/// front end to free (`CheckCache.keeps_start`), and with
/// `LSC_FREE_OFF_PATH=off` it doesn't; `lsc check` never asks, so it frees
/// the start where it did before, not after its later checks.
#[test]
fn only_a_build_keeps_the_checks_start() {
    let directory = scratch("check-start");
    program(&directory);
    let built = build_with(&directory, "on", &[]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(start_logged(&built, "lsc build: "), ["check start: kept for the front end"]);
    let off = build_with(&directory, "freeoff", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert_eq!(start_logged(&off, "lsc build: "), ["check start: freed here"]);
    let checked = check_with(&directory, "on", &[]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    assert_eq!(start_logged(&checked, "lsc check: "), ["check start: freed here"]);
}

/// Four modules for the declaration keys: `s` declares
/// `Rule`, `a` returns one, `b` reads `.weight` off `a`'s value and never
/// names `Rule`, and `c` reads neither.
const DECL_S: &str = "import t

pub struct Rule:
  weight: int
  name: str = \"r\"

pub fn tagged() -> int:
  t.tag(3)
";

/// Linked after `s` (the link takes modules breadth first), so its
/// default's value node sits past the slots after `s`'s: a default added
/// to `Rule` moves its id, and must move no digest of `t`'s.
const DECL_T: &str = "pub struct Tag:
  n: int = 1

pub fn tag(k: int) -> int:
  let total = Tag().n
  for i in [k, 2]:
    now total = total.add(i, saturate)
  total

// The loop's last function, which is checked on its own (`checkRuns`), so
// that `tag` is in a run of t's.
pub fn last() -> int:
  1
";

const DECL_A: &str = "import s

pub fn pick() -> s.Rule:
  s.Rule(weight: 3)
";

const DECL_B: &str = "import a

pub fn heavy() -> int:
  a.pick().weight
";

const DECL_C: &str = "pub fn plain() -> int:
  7
";

const DECL_MAIN: &str = "import b
import c
import s

fn main[log]():
  log(b.heavy())
  log(c.plain())
  log(s.tagged())
";

fn decl_program(directory: &Path) {
    for (dir, text) in [("s", DECL_S), ("t", DECL_T), ("a", DECL_A), ("b", DECL_B), ("c", DECL_C)] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
        std::fs::write(directory.join(format!("{dir}/{dir}.lsc")), text).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), DECL_MAIN).unwrap();
}

/// A field added to a struct checks again the modules that can read it,
/// one that only reads a field off another module's value among them, and
/// keeps the rest, a module whose own struct's default sits after the new
/// one's among them; with `LSC_CHECK_DECL_KEYS=off` every module checks
/// again, as before. Each step matches `verify` and a build without the
/// cache.
#[test]
fn a_struct_field_edit_checks_its_readers_alone() {
    let directory = scratch("declkeys");
    decl_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    edit(&directory, "s/s.lsc", "  name: str = \"r\"\n", "  name: str = \"r\"\n  spare: int = 0\n");
    let field = step(&directory);
    // a has no run of its own: its `pick` is checked at the start, whose
    // facts for a's nodes are in a's key. b reads the field off `a.pick()`
    // without naming the struct. t's struct is another, whose default's
    // value node the new default moved (the declarations' digests hold no
    // node ids, `csPutDecl`).
    assert!(
        field.misses.contains(&"b".to_string()),
        "b kept across the field edit: {}",
        text(&field.on.stderr)
    );
    for module in ["main.lsc", "c", "t"] {
        assert!(
            field.hits.contains(&module.to_string()),
            "{module} checked again: {}",
            text(&field.on.stderr)
        );
    }
    // The off cache, filled before its edit, so a hit would show.
    let off_before = build_with(&directory, "declkeysoff", &[]);
    assert!(off_before.status.success(), "{}", text(&off_before.stderr));
    edit(&directory, "s/s.lsc", "  spare: int = 0\n", "  spare: int = 1\n");
    let off = build_with(&directory, "declkeysoff", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert!(logged(&off, "hit").is_empty(), "off kept a run: {:?}", logged(&off, "hit"));
    assert!(text(&off.stderr).contains("LSC_CHECK_DECL_KEYS=off"), "{}", text(&off.stderr));
}

/// A service whose field is a struct spread of a call (an idempotency-keys
/// shape, a library's program): the spread's helper copies take
/// expression ids past the module's own (`expandSpreadsIn`), so a function
/// added to the module that reads a field moved them, the service's
/// declaration digest, D(first) and every run. The declarations' digests
/// hold no expression ids (`csPutDecl`), so D(first) stays and the other
/// module keeps its run, after two such edits.
const SPREAD_SVC: &str = "pub struct Keys:
  a: int
  b: int = 2

pub fn keys0() -> Keys:
  Keys(a: 1)

pub service Store:
  let keys: Keys = Keys(...keys0(), a: 3)

  fn get() -> int:
    keys.a

pub fn read() -> int:
  1
";

const SPREAD_MAIN: &str = "import svc
import c

fn main[log]():
  log(c.plain())
  log(svc.read())
";

#[test]
fn a_field_read_added_beside_a_spread_service_field_keeps_d_first() {
    // Both spread sources found leaking: a call, and a literal.
    for (name, spread, read) in [("call", "keys0()", "keys0().b"), ("literal", "Keys(a: 1)", "Keys(a: 1).b")]
    {
        let directory = scratch(&format!("spreadsvc-{name}"));
        let svc = SPREAD_SVC.replace("Keys(...keys0(), a: 3)", &format!("Keys(...{spread}, a: 3)"));
        for (dir, text) in [("svc", svc.as_str()), ("c", DECL_C)] {
            std::fs::create_dir_all(directory.join(dir)).unwrap();
            std::fs::write(directory.join(format!("{dir}/{dir}.lsc")), text).unwrap();
        }
        std::fs::write(directory.join("main.lsc"), SPREAD_MAIN).unwrap();
        let cold = step(&directory);
        assert!(cold.on.status.success(), "{name}: {}", text(&cold.on.stderr));
        for added in ["added1", "added2"] {
            let path = directory.join("svc/svc.lsc");
            let mut source = std::fs::read_to_string(&path).unwrap();
            source.push_str(&format!("\npub fn {added}() -> int:\n  {read}\n"));
            std::fs::write(&path, source).unwrap();
            let built = step(&directory);
            assert!(built.on.status.success(), "{name} {added}: {}", text(&built.on.stderr));
            let d_of = |o: &Output| d_word(&first_digest(o));
            assert_eq!(d_of(&built.on), d_of(&cold.on), "{name}: {added} moved D(first)");
            assert_eq!(
                built.hits.len(),
                2,
                "{name} {added}: hits {:?}: {}",
                built.hits,
                text(&built.on.stderr)
            );
            assert_eq!(built.misses, vec!["svc".to_string()], "{name} {added}: {}", text(&built.on.stderr));
        }
    }
    // `LSC_CHECK_DECL_KEYS=off` keys as main did: the same edit moves
    // D(first) there, through the helper's expression ids.
    let directory = scratch("spreadsvc-off");
    for (dir, text) in [("svc", SPREAD_SVC), ("c", DECL_C)] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
        std::fs::write(directory.join(format!("{dir}/{dir}.lsc")), text).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), SPREAD_MAIN).unwrap();
    let cold = build_with(&directory, "declkeysoff", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let path = directory.join("svc/svc.lsc");
    let mut source = std::fs::read_to_string(&path).unwrap();
    source.push_str("\npub fn added1() -> int:\n  keys0().b\n");
    std::fs::write(&path, source).unwrap();
    let built = build_with(&directory, "declkeysoff", &[]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let d_of = |o: &Output| d_word(&first_digest(o));
    assert_ne!(d_of(&built), d_of(&cold), "off kept D(first), so it does not key as main did");
    assert!(logged(&built, "hit").is_empty(), "off kept a run: {:?}", logged(&built, "hit"));
}

/// The type reach's seeds, each by a module that reaches `s`'s structs one
/// way only:
/// - y builds `s.Rule` and reads a field (a name seed, found by its short
///   name, since the struct's linked name is `s::Rule`);
/// - m reads a field off a method's result (`h.Holder.rule`);
/// - n reads a field of a struct inside another (`o.Outer.inner`);
/// - r builds one through an alias (`type R = s.Rule`), and ch through a
///   chain of three aliases in other modules;
/// - l reads a cyclic struct (`s.Link`, whose field holds `List<Link>`);
/// - q names `z.Spare`, a short name a struct of `s` takes later; in part
///   1 that new struct moves D(first), so q's miss does not show the name
///   seed.
///
/// Each module has a last function after the one in its run, since the
/// loop's last function is checked on its own (`checkRuns`).
const SEEDS_S: &str = "pub struct Rule:
  weight: int
  name: str = \"r\"

pub struct Unread:
  n: int = 0

pub struct Link:
  n: int = 0
  next: List<Link> = []
";
const SEEDS_Y: &str =
    "import s\n\npub fn made() -> int:\n  s.Rule(weight: 3).weight\n\npub fn lastY() -> int:\n  1\n";
const SEEDS_H: &str = "import s

pub struct Holder:
  n: int = 0

  fn rule(self) -> s.Rule:
    s.Rule(weight: self.n)

pub fn holder() -> Holder:
  Holder()
";
const SEEDS_M: &str =
    "import h\n\npub fn viaMethod() -> int:\n  h.holder().rule().weight\n\npub fn lastM() -> int:\n  1\n";
const SEEDS_O: &str = "import s

pub struct Outer:
  inner: s.Rule

pub fn outer() -> Outer:
  Outer(inner: s.Rule(weight: 1))
";
const SEEDS_N: &str =
    "import o\n\npub fn nested() -> int:\n  o.outer().inner.weight\n\npub fn lastN() -> int:\n  1\n";
const SEEDS_R: &str = "import s\n\ntype R = s.Rule\n\npub fn viaAlias() -> int:\n  R(weight: 2).weight\n\npub fn lastR() -> int:\n  1\n";
/// A chain of aliases across modules, so the reader names only the outer
/// one: `a1.A1 = s.Rule`, `a2.A2 = a1.A1`, `a3.A3 = a2.A2`, and ch builds an
/// `a3.A3`. ch reaches `Rule` only by following three aliases, so the test
/// fails with the rounds bounded at 2 or fewer.
const SEEDS_A1: &str = "import s\n\npub type A1 = s.Rule\n";
const SEEDS_A2: &str = "import a1\n\npub type A2 = a1.A1\n";
const SEEDS_A3: &str = "import a2\n\npub type A3 = a2.A2\n";
const SEEDS_A: &str =
    "import a3\n\npub fn viaChain() -> int:\n  a3.A3(weight: 4).weight\n\npub fn lastA() -> int:\n  1\n";
const SEEDS_L: &str =
    "import s\n\npub fn linked() -> int:\n  s.Link().next.length()\n\npub fn lastL() -> int:\n  1\n";
const SEEDS_Z: &str = "pub struct Spare:\n  n: int\n";
const SEEDS_Q: &str =
    "import z\n\npub fn holds() -> int:\n  z.Spare(n: 1).n\n\npub fn lastQ() -> int:\n  1\n";
const SEEDS_MAIN: &str = "import y
import m
import n
import r
import ch
import l
import q
import c

fn main[log]():
  log(y.made())
  log(m.viaMethod())
  log(n.nested())
  log(r.viaAlias())
  log(ch.viaChain())
  log(l.linked())
  log(q.holds())
  log(c.plain())
";

#[test]
fn the_type_reach_moves_each_seeds_reader_and_no_other() {
    let directory = scratch("declseeds");
    for (dir, text) in [
        ("s", SEEDS_S),
        ("y", SEEDS_Y),
        ("h", SEEDS_H),
        ("m", SEEDS_M),
        ("o", SEEDS_O),
        ("n", SEEDS_N),
        ("r", SEEDS_R),
        ("a1", SEEDS_A1),
        ("a2", SEEDS_A2),
        ("a3", SEEDS_A3),
        ("ch", SEEDS_A),
        ("l", SEEDS_L),
        ("z", SEEDS_Z),
        ("q", SEEDS_Q),
        ("c", DECL_C),
    ] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
        std::fs::write(directory.join(format!("{dir}/{dir}.lsc")), text).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), SEEDS_MAIN).unwrap();
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let check = |what: &str, built: &Step, missed: &[&str], kept: &[&str]| {
        assert!(built.on.status.success(), "{what}: {}", text(&built.on.stderr));
        for module in missed {
            assert!(
                built.misses.contains(&module.to_string()),
                "{what}: {module} kept: {}",
                text(&built.on.stderr)
            );
        }
        for module in kept {
            assert!(
                built.hits.contains(&module.to_string()),
                "{what}: {module} checked again: {}",
                text(&built.on.stderr)
            );
        }
    };
    edit(&directory, "s/s.lsc", "  name: str = \"r\"\n", "  name: str = \"r\"\n  spare: int = 0\n");
    let rule = step(&directory);
    check("a field of Rule", &rule, &["y", "m", "n", "r", "ch"], &["l", "q", "c"]);
    edit(
        &directory,
        "s/s.lsc",
        "pub struct Unread:\n  n: int = 0\n",
        "pub struct Unread:\n  n: int = 0\n  m: int = 0\n",
    );
    let unread = step(&directory);
    check("a field of a struct no module reads", &unread, &[], &["y", "m", "n", "r", "ch", "l", "q", "c"]);
    edit(&directory, "s/s.lsc", "  next: List<Link> = []\n", "  next: List<Link> = []\n  k: int = 0\n");
    let link = step(&directory);
    check("a field of a cyclic struct", &link, &["l"], &["y", "m", "n", "r", "ch", "q", "c"]);
    let path = directory.join("s/s.lsc");
    let mut source = std::fs::read_to_string(&path).unwrap();
    source.push_str("\npub struct Spare:\n  m: int = 0\n");
    std::fs::write(&path, source).unwrap();
    // A new struct is a new type in D(first)'s type table, so in part 1
    // every run checks again (type ids by name are part 2); q must miss
    // in any case, since it holds the new struct's short name.
    let spare = step(&directory);
    check("a struct added under a short name q holds", &spare, &["q"], &[]);
}

/// A module of two files whose second holds a service with a field the
/// start checks, a call (as in a `Store.st = emptyState()` field): the start's facts by node for that
/// field (`capability_passes` and the rest) belong to the module's key, not
/// D(first). Growing the first file past its file slot moves the second
/// file's node ids; D(first) must stay, and the other module keep its run
/// (a Nov 26 leak: every run missed on such an edit).
const SLOT_A: &str = "pub fn first() -> int:\n  1\n";
const SLOT_Z: &str = "pub service Stamped:
  let made: int = madeAt()

  fn age() -> int:
    made

fn madeAt() -> int:
  41

struct Kit:
  n: int

fn bumped(k: Kit) -> int:
  k.n

pub fn ticks() -> int:
  let total = 0
  for i in [1, 2]:
    now total = total.add(i, saturate)
  total
";
const SLOT_MAIN: &str = "import svm
import c

fn main[log]():
  log(svm.ticks())
  log(c.plain())
";

#[test]
fn a_file_grown_past_its_slot_keeps_d_first_beside_a_service_field() {
    // The field a plain call, then one that calls a method (which probes,
    // so the start leaves its probes behind).
    // And one that calls a method by a name the program defines as its own
    // function on the receiver's type (`own_probes`).
    for (name, field) in [("call", "madeAt()"), ("method", "[1, 2].length()"), ("own", "Kit(n: 1).bumped()")]
    {
        grown_beside_service(name, field);
    }
}

fn grown_beside_service(name: &str, field: &str) {
    let directory = scratch(&format!("slotsvc-{name}"));
    std::fs::create_dir_all(directory.join("svm")).unwrap();
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(directory.join("svm/a.lsc"), SLOT_A).unwrap();
    std::fs::write(
        directory.join("svm/z.lsc"),
        SLOT_Z.replace("madeAt()\n\n  fn", &format!("{field}\n\n  fn")),
    )
    .unwrap();
    std::fs::write(directory.join("c/c.lsc"), DECL_C).unwrap();
    std::fs::write(directory.join("main.lsc"), SLOT_MAIN).unwrap();
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let mut more = String::from(SLOT_A);
    for i in 0..4 {
        more.push_str(&format!("\npub fn grown{i}(x: int) -> int:\n  x.add({i}, saturate)\n"));
    }
    std::fs::write(directory.join("svm/a.lsc"), more).unwrap();
    let grown = step(&directory);
    assert!(grown.on.status.success(), "{}", text(&grown.on.stderr));
    // The edit steps the file's slot and not the module's: the module's
    // base, and so c's, stays.
    let bases = |o: &Output| {
        text(&o.stderr)
            .lines()
            .find(|l| l.contains("modules at"))
            .unwrap_or_else(|| panic!("no `modules at` line: {}", text(&o.stderr)))
            .to_string()
    };
    assert_eq!(
        bases(&grown.on),
        bases(&cold.on),
        "the edit stepped a module's slot, so the test shows nothing"
    );
    let d_of = |o: &Output| d_word(&first_digest(o));
    assert_eq!(
        d_of(&grown.on),
        d_of(&cold.on),
        "the grown file moved D(first): {} / {}",
        first_digest(&cold.on),
        first_digest(&grown.on)
    );
    assert!(grown.hits.contains(&"c".to_string()), "c checked again: {}", text(&grown.on.stderr));
}

/// A module of three files, each a file group of its own under the
/// "groups" ways' floor of one function (`checkFileGroups`): b.lsc's
/// functions call a.lsc's, and c.lsc's read a struct b.lsc declares. Each
/// file's `pad` function gives it a slot of more than a 32nd of the
/// module's, the floor of a group's node ids.
const GROUPED_A: &str = "pub fn base() -> str:
  \"40\"

pub fn lateN() -> int:
  Late(n: 1).n

pub fn more() -> str:
  base() + \"1\"

pub fn padA() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const GROUPED_B: &str = "pub struct Box:
  size: int = 2

pub fn middle() -> str:
  base() + more()

pub fn word() -> str:
  \"40\"

pub fn padB() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const GROUPED_C: &str = "pub struct Late:
  n: int = 1

pub fn sized() -> str:
  f'${Box(size: 3).size}' + middle()

pub fn tail() -> str:
  word() + \"40\"

pub fn padC() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const GROUPED_MAIN: &str = "import m

fn main[log]():
  log(m.sized())
  log(m.tail())
";

fn grouped_program(directory: &Path) {
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(directory.join("m/a.lsc"), GROUPED_A).unwrap();
    std::fs::write(directory.join("m/b.lsc"), GROUPED_B).unwrap();
    std::fs::write(directory.join("m/c.lsc"), GROUPED_C).unwrap();
    std::fs::write(directory.join("main.lsc"), GROUPED_MAIN).unwrap();
}

/// A parameter's default that runs when
/// the program runs, as the CI service core's `sharedHostsTsc`'s
/// `wait_ms: int = tscWaitMs()`, is the body of a hidden function of its
/// module (`runtimeDefaults`), `base$n$default` here. The function is
/// made at the module's tail inside its slot, so in its last file's
/// group, while its type and its body, the default as written, stay in
/// the slot of the file that declares the parameter. So the hidden
/// function's run holds another group's nodes (`checkRunTouches`; on
/// a large program, 30 such runs of one module and one of lsc/tls_client), and its
/// key takes that group's content (`checkRunContents`): an edit to the
/// default checks the last group again, and `verify` and the bytes match
/// a build without the cache (`step_ways`). The call that stands for the
/// default is made at the tail as well, so the declaring file's group
/// holds a node of the last group too, and an edit to the last file
/// checks the declaring file's group again.
#[test]
fn a_run_time_default_misses_the_group_that_holds_its_function() {
    let directory = scratch("defaultholds");
    grouped_program(&directory);
    edit(
        &directory,
        "m/a.lsc",
        "pub fn base() -> str:\n  \"40\"",
        "pub fn waitN() -> int:\n  4\n\npub fn base(n: int = waitN()) -> str:\n  f'${n}0'",
    );
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    for group in ["m group 0", "m group 1", "m group 2"] {
        assert!(cold.misses.contains(&group.to_string()), "{group} not checked: {}", text(&cold.on.stderr));
    }
    let warm = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(warm.misses.is_empty(), "a warm build checked {:?}", warm.misses);
    // The default edited in a.lsc: its own group misses, and so does the
    // last group, c.lsc's, which holds the hidden function; b.lsc's
    // `middle`, which calls `base()`, is read back, as the call's types
    // did not move.
    edit(&directory, "m/a.lsc", "pub fn base(n: int = waitN())", "pub fn base(n: int = waitN() + 1)");
    let default = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(default.misses, names(&["m group 0", "m group 2"]), "{}", text(&default.on.stderr));
    // The other way: the call that stands for the default, which the
    // parameter now holds, is made at the tail too, so `base`'s run in
    // a.lsc's group holds a node of c.lsc's group. A body edit in c.lsc
    // checks a.lsc's group again with its own (as on a large program's
    // function); b.lsc's, which holds neither, is read back.
    edit(&directory, "m/c.lsc", "word() + \"40\"", "word() + \"fresh\"");
    let body = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(body.misses, names(&["m group 0", "m group 2"]), "{}", text(&body.on.stderr));
}

/// A file that outgrows its slot (modules.lsc, `fileSlot`) moves every
/// later file of its module by the same count of node ids: the same
/// groups at two positions. Their keys hold their own size and number, not
/// their offset in the module, and the check's regions are a region a file
/// (check_state.lsc, `nodeRegionsOf`), so their kept entries read their
/// ids where they moved: only the grown file's group misses. Before,
/// every group held every group's bounds, and a function added to one file
/// of a large core module missed all its groups (Nov 29). `verify` checks
/// every replay, and the bytes match a build without the cache
/// (`step_ways`).
#[test]
fn a_file_that_outgrows_its_slot_keeps_the_later_files_groups() {
    let directory = scratch("fileslotgrown");
    grouped_program(&directory);
    // A closure in c.lsc: its expression id counts from its file's first
    // node (`csExprBase`), as a struct literal's field's does.
    edit(
        &directory,
        "m/c.lsc",
        "pub fn tail() -> str:",
        "pub fn bumped() -> List<int>:\n  [1, 2].map(x => x.add(1, saturate))\n\npub fn tail() -> str:",
    );
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(text(&cold.on.stderr).contains("1 cut at their files"), "{}", text(&cold.on.stderr));
    // A function of more nodes than a.lsc's slot has to spare.
    let words: Vec<String> = (0..120).map(|k| format!("\"w{k}\"")).collect();
    edit(
        &directory,
        "m/a.lsc",
        "pub fn more() -> str:",
        &format!("pub fn grown() -> List<str>:\n  [{}]\n\npub fn more() -> str:", words.join(", ")),
    );
    let grown = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(grown.misses, names(&["m group 0"]), "{}", text(&grown.on.stderr));
    for group in ["m group 1", "m group 2"] {
        assert!(grown.hits.contains(&group.to_string()), "{group} checked again: {:?}", grown.hits);
    }
}

/// An edit inside the last file's slot: a.lsc calls `tail` in c.lsc, the
/// module's last file, and `tail`'s body gains nodes. Only c.lsc's group
/// misses. The last file's region ends at its own slot's end
/// (check_cache.lsc, `checkFileRegions`), so the edit resizes no region and
/// the check reads its kept entries back with no remap. A kept entry names
/// its callees by name, not by node id, so this shows no regression, not a
/// refusal the region's end would cause.
#[test]
fn an_edit_inside_the_last_files_slot_keeps_the_groups_that_call_into_it() {
    let directory = scratch("lastfileedit");
    grouped_program(&directory);
    edit(
        &directory,
        "m/a.lsc",
        "pub fn more() -> str:",
        "pub fn callsTail() -> str:\n  tail()\n\npub fn more() -> str:",
    );
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(text(&cold.on.stderr).contains("1 cut at their files"), "{}", text(&cold.on.stderr));
    // Nodes added to `tail`'s body, inside c.lsc's slot.
    edit(&directory, "m/c.lsc", "word() + \"40\"", "word() + \"4\" + \"1\" + \"0\"");
    let body = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(body.misses, names(&["m group 2"]), "{}", text(&body.on.stderr));
}

/// The same for lines: 400 blank lines in a.lsc outgrow its line slot
/// (modules.lsc, `fileLineSlot`) and move every later file's lines. In a
/// later file, c.lsc here, an accessor's parameter (cases.lsc,
/// `accessorParam`) counts its line from the file's first, under its tag
/// (modules.lsc, `madeNamePlace`, `fileNameTag`). A `for` loop over tuples,
/// a method, a defaulted field and the hidden `proc` module are in the
/// program too, but too few to need `csFilePlaces`, `checkSideTexts` or
/// `moduleLinesOwn` here: this test does not fail without them (their unit
/// tests in compiler/lsc/check_cache.test.lsc do). So only a.lsc's group
/// misses. Before, every later group missed (Nov 29).
#[test]
fn lines_added_to_an_earlier_file_keep_the_later_files_groups() {
    let directory = scratch("filelinesgrown");
    grouped_program(&directory);
    // In c.lsc: an accessor, a `for` loop over tuples, a literal that
    // leaves a field to its default, and (below) a method.
    edit(
        &directory,
        "m/c.lsc",
        "pub fn tail() -> str:",
        concat!(
            "pub fn named() -> List<int>:\n  [Box(size: 1), Box(size: 2)].map(.size)\n\n",
            "pub fn summed() -> int:\n  let total = 0\n  for (a, b) in [(1, 2), (3, 4)]:\n    now total = total.add(a, saturate).add(b, saturate)\n  total\n\n",
            "pub fn lateDefault() -> int:\n  Late().n\n\n",
            "pub fn tail() -> str:",
        ),
    );
    edit(
        &directory,
        "m/c.lsc",
        "pub struct Late:\n  n: int = 1\n",
        "pub struct Late:\n  n: int = 1\n\n  fn twice(self) -> int:\n    self.n.mul(2, saturate)\n",
    );
    // A call of `proc.output`, so the link adds the hidden `proc` module.
    edit(
        &directory,
        "main.lsc",
        "fn main[log]():\n",
        "fn main[log, proc]():\n  r <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000)\n  if r is IoError: return\n",
    );
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(text(&cold.on.stderr).contains("1 cut at their files"), "{}", text(&cold.on.stderr));
    edit(
        &directory,
        "m/a.lsc",
        "pub fn more() -> str:",
        &format!("{}pub fn more() -> str:", "\n".repeat(400)),
    );
    let grown = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(grown.misses, names(&["m group 0"]), "{}", text(&grown.on.stderr));
    for group in ["m group 1", "m group 2"] {
        assert!(grown.hits.contains(&group.to_string()), "{group} checked again: {:?}", grown.hits);
    }
}

/// An edit to one file's
/// bodies checks that file's group again and replays its module's other
/// groups, whose deltas name the edited file's nodes only where they sit
/// (`csForeign`); `verify` checks every replay, and the bytes match a
/// build without the cache (`step_ways`). Nodes and a function added to
/// the last file miss its group alone; so does a function added to the
/// first file, since each file numbers its expression ids from its own
/// first node id. A group
/// that reads an edited file's declaration misses, before the edited file
/// or after it. Under `LSC_CHECK_FILE_GROUPS=off` the module is one run
/// again.
#[test]
fn an_edit_to_one_file_keeps_its_modules_other_groups() {
    let directory = scratch("filegroups");
    grouped_program(&directory);
    let groups = ["m group 0", "m group 1", "m group 2"];
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    for group in groups {
        assert!(cold.misses.contains(&group.to_string()), "{group} not checked: {}", text(&cold.on.stderr));
    }
    assert!(text(&cold.on.stderr).contains("1 cut at their files"), "{}", text(&cold.on.stderr));
    let warm = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(warm.misses.is_empty(), "a warm build checked {:?}", warm.misses);
    // A body edit in c.lsc, the last file, with a word no file of the
    // module held: each group's reach holds its own nodes' texts and start
    // facts (`checkTypeReachUnits`' units), so only c.lsc's group moves.
    edit(&directory, "m/c.lsc", "word() + \"40\"", "word() + \"fresh\"");
    let body = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(body.misses, names(&["m group 2"]), "{}", text(&body.on.stderr));
    for group in ["m group 0", "m group 1"] {
        assert!(body.hits.contains(&group.to_string()), "{group} checked again: {:?}", body.hits);
    }
    // Nodes added to the same function: its file's later nodes move,
    // inside its file's slot.
    edit(&directory, "m/c.lsc", "word() + \"fresh\"", "word() + \"fresh\" + \"40\"");
    let moved = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(moved.misses, names(&["m group 2"]), "{}", text(&moved.on.stderr));
    // A function added to c.lsc that no other file names: each group's
    // free names are those its own texts hold (`checkNameDigests`), so it
    // moves c.lsc's group alone.
    edit(
        &directory,
        "m/c.lsc",
        "pub fn tail() -> str:",
        "pub fn added() -> str:\n  \"40\"\n\npub fn tail() -> str:",
    );
    let added = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(added.misses, names(&["m group 2"]), "{}", text(&added.on.stderr));
    // An edit to b.lsc, the middle file: the groups before and after it
    // are read back, since its run leaves later runs what it left before
    // (D's chain).
    edit(&directory, "m/b.lsc", "  \"40\"\n", "  \"1\"\n");
    let middle = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(middle.misses, names(&["m group 1"]), "{}", text(&middle.on.stderr));
    // A group that depends on an edited file misses. b.lsc's struct's field narrowed: c.lsc builds a Box, so its
    // group misses with b.lsc's own, and a.lsc's group is read back.
    edit(&directory, "m/b.lsc", "  size: int = 2", "  size: int in 0..9 = 2");
    let field = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(field.misses, names(&["m group 1", "m group 2"]), "{}", text(&field.on.stderr));
    // c.lsc's struct's field narrowed: a.lsc builds a Late, so its group,
    // which comes before the edited file (so D's chain alone could not
    // move it), misses with c.lsc's own; b.lsc never names it and is read
    // back.
    edit(&directory, "m/c.lsc", "  n: int = 1", "  n: int in 0..9 = 1");
    let earlier = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(earlier.misses.contains(&"m group 0".to_string()), "{}", text(&earlier.on.stderr));
    assert!(earlier.misses.contains(&"m group 2".to_string()), "{}", text(&earlier.on.stderr));
    assert!(earlier.hits.contains(&"m group 1".to_string()), "{}", text(&earlier.on.stderr));
    // a.lsc's `base` given a parameter with a default: b.lsc calls it, so
    // its group misses with a.lsc's own. (c.lsc never names it; whether it
    // is read back follows from what the edited runs leave for later ones,
    // D's chain, as across modules, and is not asserted.)
    edit(&directory, "m/a.lsc", "pub fn base() -> str:", "pub fn base(n: int = 0) -> str:");
    let signature = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(signature.misses.contains(&"m group 0".to_string()), "{}", text(&signature.on.stderr));
    assert!(signature.misses.contains(&"m group 1".to_string()), "{}", text(&signature.on.stderr));
    // A function added to a.lsc, the first file, with expressions that
    // move its own later ids. Its group misses, and the later groups, whose
    // field reads (`Box(size: 3).size`) hold expression ids, are read back:
    // each file of a slotted module numbers its expression ids from its
    // own first node id (parser.lsc `closeFile`, parse_parts.lsc
    // `joinedParts`), so a.lsc's new
    // expressions move none of b.lsc's or c.lsc's. Every replay verifies
    // (`step_ways`).
    edit(
        &directory,
        "m/a.lsc",
        "pub fn more() -> str:",
        "pub fn early() -> str:\n  \"40\" + \"1\"\n\npub fn more() -> str:",
    );
    let first = step_ways(&directory, "groups", "groupsv", &[]);
    assert_eq!(first.misses, names(&["m group 0"]), "{}", text(&first.on.stderr));
    // With groups off, the same kind of edit checks the whole module.
    let off_cold = build_with(&directory, "groupsoff", &[]);
    assert!(off_cold.status.success(), "{}", text(&off_cold.stderr));
    assert!(text(&off_cold.stderr).contains("LSC_CHECK_FILE_GROUPS=off"), "{}", text(&off_cold.stderr));
    edit(&directory, "m/b.lsc", "  \"1\"\n", "  \"40\"\n");
    let off = build_with(&directory, "groupsoff", &[]);
    assert_eq!(logged(&off, "miss"), names(&["m"]), "{}", text(&off.stderr));
}

/// A module of three files whose later file reads, by name alone, an
/// interface, a tag type, a type alias and a constant the first file
/// declares: the tag type, the alias
/// and the constant each edited, a struct of another file given the
/// interface, and the constant moved to another file, each under `verify`
/// (`step_ways`, which also compares the bytes with a build without the
/// cache).
const READS_A: &str = "pub interface Named:
  fn name(self) -> str

pub type Tone = .low | .high

pub type Label = str

pub const limit = 3

pub fn padA() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const READS_B: &str = "pub struct Dog impl Named:
  tag: str

  fn name(self) -> str:
    \"dog \" + self.tag

pub fn padB() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const READS_C: &str = "pub fn called<T: Named>(n: T) -> str:
  n.name()

pub fn toneOf() -> Tone:
  .low

pub fn labelled() -> Label:
  \"40\"

pub fn limited() -> int:
  limit

pub fn padC() -> List<str>:
  [\"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\", \"40\"]
";

const READS_MAIN: &str = "import m

fn main[log]():
  log(m.called(m.Dog(tag: \"rex\")))
  log(m.labelled())
  log(m.limited())
";

#[test]
fn a_read_by_name_from_another_file_verifies_and_a_changed_tag_misses() {
    let directory = scratch("filegroupreads");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(directory.join("m/a.lsc"), READS_A).unwrap();
    std::fs::write(directory.join("m/b.lsc"), READS_B).unwrap();
    std::fs::write(directory.join("m/c.lsc"), READS_C).unwrap();
    std::fs::write(directory.join("main.lsc"), READS_MAIN).unwrap();
    let cold = step_ways(&directory, "groups", "groupsv", &[]);
    assert!(
        cold.misses.contains(&"m group 2".to_string()),
        "c.lsc not its own group: {}",
        text(&cold.on.stderr)
    );
    let step = |what: &str, file: &str, from: &str, to: &str, misses: &[&str]| {
        edit(&directory, file, from, to);
        let built = step_ways(&directory, "groups", "groupsv", &[]);
        for group in misses {
            assert!(
                built.misses.contains(&group.to_string()),
                "{what}: {group} read back: {}",
                text(&built.on.stderr)
            );
        }
        built
    };
    // Every step is under `verify` and compares the bytes with a build
    // without the cache. Where the reader's check reads what changed, as
    // a tag of the type it returns, its group must miss; where it reads
    // nothing that changed (a constant's value, a widened alias its value
    // still fits), a read back is right and `verify` confirms it.
    // A tag added to the type c.lsc returns.
    step(
        "a tag",
        "m/a.lsc",
        "pub type Tone = .low | .high",
        "pub type Tone = .low | .mid | .high",
        &["m group 2"],
    );
    // The alias c.lsc returns, widened: `verify` confirms whatever is read
    // back (c.lsc's "40" checks the same against either). Narrowed under a
    // body it no longer fits, it moves D(first) and every run misses, with
    // or without groups (checked by hand).
    step("an alias", "m/a.lsc", "pub type Label = str", "pub type Label = str | null", &[]);
    // The constant c.lsc returns, changed: its check reads the constant's
    // type, not its value, so `verify` confirms a read back.
    step("a constant", "m/a.lsc", "pub const limit = 3", "pub const limit = 4", &[]);
    // A struct of another file given the interface whose method c.lsc
    // calls on an interface value: verified; whether c.lsc misses is
    // reported, not asserted (its check reads the method's signature,
    // which did not change).
    let implemented = step(
        "an impl",
        "m/b.lsc",
        "pub struct Dog impl Named:",
        "pub struct Cat impl Named:\n  tag: str\n\n  fn name(self) -> str:\n    \"cat \" + self.tag\n\npub struct Dog impl Named:",
        &[],
    );
    eprintln!("an impl added in b.lsc: misses {:?}", implemented.misses);
    // The constant moved from a.lsc to b.lsc.
    edit(&directory, "m/a.lsc", "pub const limit = 4\n", "");
    step(
        "a moved constant",
        "m/b.lsc",
        "pub struct Cat impl Named:",
        "pub const limit = 4\n\npub struct Cat impl Named:",
        &[],
    );
}

/// A value of `LSC_CHECK_FILE_GROUPS` that is not a mode is refused.
#[test]
fn a_file_groups_mode_that_is_not_one_is_refused() {
    let directory = scratch("filegroupsmode");
    grouped_program(&directory);
    let mut command = lsc_command();
    command
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_FILE_GROUPS", "files")
        .args(["build", "main.lsc", "-o", "out"]);
    let output = output_of(&mut command);
    assert!(!output.status.success());
    assert!(
        text(&output.stderr)
            .contains("error: LSC_CHECK_FILE_GROUPS=files is not a mode of lsc's file groups"),
        "{}",
        text(&output.stderr)
    );
}

const MOVE_A: &str = "pub fn first(n: int in 0..100) -> int in 0..101:
  n + 1

pub fn second(n: int in 0..100) -> int in 0..102:
  n + 2
";

const MOVE_B: &str = "pub struct Tally:
  n: int in 0..100
  w: int = 1

pub fn counted(t: Tally) -> int in 0..200:
  m = t.n * 2
  m

pub fn named() -> str:
  \"b\"

pub fn spare() -> int:
  Tally(n: 3).w

pub fn summed(ts: List<Tally>) -> int:
  ns = ts.map(.n)
  doubled = ns.map(x => x.mul(2, saturate))
  doubled.length().add(ns.length(), saturate)
";

const MOVE_MAIN: &str = "import a
import b

fn main[log]():
  log(a.first(3))
  log(b.counted(b.Tally(n: 4)))
  log(b.named())
  log(a.second(1))
  log(b.summed([b.Tally(n: 1), b.Tally(n: 2)]))
";

/// The bases the `modules at` line of a build's log names, in order.
fn bases_of(o: &Output) -> Vec<u64> {
    let line = module_bases(o);
    let rest = line.split("modules at ").nth(1).unwrap_or("");
    let nodes = rest.split(',').next().unwrap_or("");
    nodes.split_whitespace().filter_map(|w| w.parse().ok()).collect()
}

/// The `modules at` line of a build's log, which names each module's base.
fn module_bases(o: &Output) -> String {
    text(&o.stderr)
        .lines()
        .find(|l| l.contains("modules at"))
        .unwrap_or_else(|| panic!("no `modules at` line: {}", text(&o.stderr)))
        .to_string()
}

fn move_program(directory: &Path) {
    for (file, source) in [("a/a.lsc", MOVE_A), ("b/b.lsc", MOVE_B)] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), MOVE_MAIN).unwrap();
}

/// The grown source of a: 300 private functions nobody names, enough to
/// step its module slot.
fn move_grown() -> String {
    let mut more = String::from(MOVE_A);
    for i in 0..300 {
        more.push_str(&format!("\nfn grown{i}(x: int) -> int:\n  x.add({i}, saturate).sub(1, saturate)\n"));
    }
    more
}

/// A module grown past its slot moves every later
/// module's node ids; under `LSC_CHECK_RELOCATE=on` (which `build_at` sets) their
/// keys are position-free and their kept checks are moved on read, so a
/// later module's check is kept, the same as checking it again (`step`
/// checks on, verify and off agree, bytes included). b holds an accessor
/// (`.n`, a closure past the slots), a closure literal and method calls,
/// so its kept check's closure names, interned type keys and probes are
/// all moved.
#[test]
fn a_module_grown_past_its_slot_keeps_every_later_module() {
    let directory = scratch("grow-slot");
    move_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let d = first_digest(&cold.on);
    std::fs::write(directory.join("a/a.lsc"), move_grown()).unwrap();
    let grown = step(&directory);
    assert!(grown.on.status.success(), "{}", text(&grown.on.stderr));
    let (before, after) = (bases_of(&cold.on), bases_of(&grown.on));
    assert_eq!(before.len(), 3, "main, a and b: {}", module_bases(&cold.on));
    assert_ne!(before[2], after[2], "b's base did not move, so the test shows nothing: {before:?} {after:?}");
    assert_eq!(first_digest(&grown.on), d, "the grown module moved D(first)");
    assert!(grown.misses.contains(&"a".to_string()), "a kept: {}", text(&grown.on.stderr));
    for m in ["b", "main.lsc"] {
        assert!(grown.hits.contains(&m.to_string()), "{m} checked again: {}", text(&grown.on.stderr));
    }
}

/// An entry holds only its regions' digest, and each set of
/// regions is a cache entry of its own (check_cache.lsc,
/// `checkRegionsSetKey`). Programs of other layouts built between two
/// builds of main, in the same cache (each `out-on` way shares `cache-on`),
/// write sets of their own and drop none of main's, so main's later
/// modules still move on read once a grows, as in
/// `a_module_grown_past_its_slot_keeps_every_later_module`.
#[test]
fn other_programs_between_builds_keep_a_programs_regions() {
    let directory = scratch("grow-slot-others");
    move_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    for (k, body) in ["log(b.named())", "log(a.first(1))", "log(a.second(2))"].iter().enumerate() {
        let name = format!("other{k}.lsc");
        let source = format!("import a\nimport b\n\nfn main[log]():\n  {body}\n");
        std::fs::write(directory.join(&name), source).unwrap();
        let other = build_at(&directory, "on", &[], &name);
        assert!(other.status.success(), "{name}: {}", text(&other.stderr));
    }
    std::fs::write(directory.join("a/a.lsc"), move_grown()).unwrap();
    let grown = step(&directory);
    assert!(grown.on.status.success(), "{}", text(&grown.on.stderr));
    let (before, after) = (bases_of(&cold.on), bases_of(&grown.on));
    assert_ne!(before[2], after[2], "b's base did not move, so the test shows nothing: {before:?} {after:?}");
    for m in ["b", "main.lsc"] {
        assert!(grown.hits.contains(&m.to_string()), "{m} checked again: {}", text(&grown.on.stderr));
    }
}

/// A review finding: the prune keeps the regions set that kept
/// entries name. After a grows, b's and main's kept checks still name the
/// cold build's set; the grown build reads them, so it keeps that set,
/// under a cache kept to 1 byte whose prune removes all it did not use. A
/// third build, after an edit in main.lsc, still moves and hits b's kept
/// check, which it could not do had the set been pruned. (A reader after
/// the set's first load, as after `checkKeptAhead`, is
/// check_regions_held.test.lsc's.)
#[test]
fn the_prune_keeps_the_regions_set_kept_entries_name() {
    let directory = scratch("grow-slot-prune");
    move_program(&directory);
    let cold = build_with(&directory, "kept@on", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    std::fs::write(directory.join("a/a.lsc"), move_grown()).unwrap();
    let grown = build_with(&directory, "keptprune@on", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    assert!(logged(&grown, "hit").contains(&"b".to_string()), "b checked again: {}", text(&grown.stderr));
    let (before, after) = (bases_of(&cold), bases_of(&grown));
    assert_ne!(before[2], after[2], "b's base did not move, so the test shows nothing: {before:?} {after:?}");
    edit(&directory, "main.lsc", "a.first(3)", "a.first(4)");
    let third = build_with(&directory, "keptprune@on", &[]);
    assert!(third.status.success(), "{}", text(&third.stderr));
    assert!(logged(&third, "hit").contains(&"b".to_string()), "b's set was pruned: {}", text(&third.stderr));
}

/// The checker's walk stops at the functions that only word an error
/// (reach_digest.lsc, `reachCheckStops`), so an edit to one of them keys
/// the next check as before. That is sound only because a check that
/// fails keeps no run: a run's entry waits until the whole check has
/// passed (check_cache.lsc, `checkLinkedKept`'s `pending`). Here every
/// run before the error is keyed and looked up, and none is kept, so a
/// second failing build hits none; once the error is gone, the runs are
/// kept and the next build hits them.
#[test]
fn a_check_that_fails_keeps_no_run() {
    let directory = scratch("fail-keeps-none");
    move_program(&directory);
    // b is the last module the loop checks (`modules at` main, a, b), so
    // main's and a's runs, and b's own before it, are checked first.
    let broken = format!("{MOVE_B}\nfn broken() -> int:\n  \"text\"\n");
    std::fs::write(directory.join("b/b.lsc"), &broken).unwrap();
    let first = build_with(&directory, "on", &[]);
    assert!(!first.status.success(), "the broken program built:\n{}", text(&first.stderr));
    let second = build_with(&directory, "on", &[]);
    assert!(!second.status.success(), "{}", text(&second.stderr));
    assert!(!logged(&second, "miss").is_empty(), "no run was keyed: {}", text(&second.stderr));
    assert!(logged(&second, "hit").is_empty(), "a failed check kept a run: {}", text(&second.stderr));
    std::fs::write(directory.join("b/b.lsc"), MOVE_B).unwrap();
    let fixed = build_with(&directory, "on", &[]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    // An edit to b checks the program again, past the build's own cache.
    std::fs::write(directory.join("b/b.lsc"), format!("{MOVE_B}\nfn extra() -> int:\n  4\n")).unwrap();
    let again = build_with(&directory, "on", &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(
        logged(&again, "hit").contains(&"a".to_string()),
        "a not kept once the check passed: {}",
        text(&again.stderr)
    );
}

/// `LSC_CHECK_RELOCATE=off`, the kill switch: the same grow keys b by its
/// ids as they are, so b misses, and the build's bytes are a cold one's.
#[test]
fn the_grow_with_relocation_off_misses_the_later_module_and_builds_alike() {
    let directory = scratch("grow-off");
    move_program(&directory);
    let warm = build_with(&directory, "norelocate@off-cache", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    std::fs::write(directory.join("a/a.lsc"), move_grown()).unwrap();
    let grown = build_with(&directory, "norelocate@off-cache", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    assert!(
        logged(&grown, "miss").contains(&"b".to_string()),
        "b kept with relocation off: {}",
        text(&grown.stderr)
    );
    let cold = build_with(&directory, "off", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    assert!(bytes("norelocate@off-cache") == bytes("off"), "relocation off gave other bytes");
    assert_eq!(printed(&grown), printed(&cold), "relocation off printed otherwise");
}

/// A module added or removed. Before relocation, D held the module
/// count, so every run missed, the root's included. Under
/// `LSC_CHECK_RELOCATE` D holds no count, so D stays and the runs checked
/// before the edited module keep their checks (the root here), and the
/// program builds alike once the new one is removed again. Runs after the edited
/// module miss when its change moves its cross digest (prs/ of this change
/// names that limit). `step` checks on, verify and off agree.
#[test]
fn a_module_added_or_removed_keeps_d_and_the_runs_before_it() {
    let directory = scratch("module-add");
    move_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let d = first_digest(&cold.on);
    std::fs::create_dir_all(directory.join("aa")).unwrap();
    std::fs::write(
        directory.join("aa/aa.lsc"),
        "pub fn early() -> int:\n  7\n\npub fn later() -> int:\n  8\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("a/a.lsc"),
        format!("import aa\n\n{MOVE_A}\nfn third() -> int:\n  aa.early()\n"),
    )
    .unwrap();
    let added = step(&directory);
    assert!(added.on.status.success(), "{}", text(&added.on.stderr));
    let (before, after) = (bases_of(&cold.on), bases_of(&added.on));
    assert_eq!(after.len(), before.len() + 1, "no module added: {before:?} {after:?}");
    assert_eq!(first_digest(&added.on), d, "the added module moved D(first)");
    assert!(
        added.hits.contains(&"main.lsc".to_string()),
        "the root checked again: {}",
        text(&added.on.stderr)
    );
    std::fs::remove_dir_all(directory.join("aa")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), MOVE_A).unwrap();
    // The program is the cold one again, which the build's own cache
    // answers whole, without a check; on, verify and off still agree.
    let removed = step(&directory);
    assert!(removed.on.status.success(), "{}", text(&removed.on.stderr));
}

/// Relocation is on by default: it was off from a change on Nov 26
/// (the incident) until a later fix, after a change moved ids past the slots by their
/// own section.
/// With the switch unset a build logs no "check relocation" line, which it
/// logs only when off, the kill switch.
#[test]
fn relocation_is_on_by_default() {
    let directory = scratch("relocate-default");
    move_program(&directory);
    let built = build_with(&directory, "default", &[]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(
        !text(&built.stderr).contains("lsc build: check relocation:"),
        "relocation is not on by default: {}",
        text(&built.stderr)
    );
    // The line the default's test looks for is the one a build with
    // relocation off logs, so a change of its words fails here too.
    let off = build_with(&directory, "norelocate", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert!(
        text(&off.stderr).lines().any(|line| line == "lsc build: check relocation: LSC_CHECK_RELOCATE=off"),
        "a build with relocation off did not say so: {}",
        text(&off.stderr)
    );
}

/// A module whose closure is made after a bounds fact ended: the closure's
/// definition holds the flow, with the ended fact's lines (a kept run's
/// delta holds lines as they were). z follows it, so its run is not the
/// loop's last.
const ENDED_E: &str = "pub fn ended(xs: List<int>) -> int:\n  let ys = xs\n  let i = 0\n  if i < ys.length():\n    now ys = [1, 2]\n  [i].map(x => x.add(1, saturate)).length()\n\npub fn spare() -> int:\n  3\n";

fn ended_program(directory: &Path) {
    std::fs::create_dir_all(directory.join("e")).unwrap();
    std::fs::create_dir_all(directory.join("z")).unwrap();
    std::fs::write(directory.join("e/e.lsc"), ENDED_E).unwrap();
    std::fs::write(directory.join("z/z.lsc"), "pub fn last() -> int:\n  9\n\npub fn other() -> int:\n  10\n")
        .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import e\nimport z\n\nfn main[log]():\n  log(e.ended([1]).add(z.last(), saturate))\n",
    )
    .unwrap();
}

/// Nov 26, 2026: one comment line at the top of a file moved every line
/// below it in that file, which a relocated module's content left out, so
/// its run hit and replayed its ended fact's old line, and verify refused
/// it (the CI service's cicore). The module's own lines are now in its content
/// from its file's first line (`csFileLine`), so it misses, and z is kept.
#[test]
fn a_comment_line_at_the_top_of_a_file_misses_its_module_alone() {
    let directory = scratch("own-lines-top");
    ended_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    std::fs::write(directory.join("e/e.lsc"), format!("// a comment line\n{ENDED_E}")).unwrap();
    let moved = step(&directory);
    assert!(moved.on.status.success(), "{}", text(&moved.on.stderr));
    assert!(moved.misses.contains(&"e".to_string()), "e was kept with its lines moved: {:?}", moved.hits);
    assert!(moved.hits.contains(&"z".to_string()), "z missed: {:?}", moved.misses);
}

/// The same with a blank line added inside the function's body, above the
/// closure: no node changes, only the lines below it.
#[test]
fn a_line_added_above_a_closure_misses_its_module_alone() {
    let directory = scratch("own-lines-body");
    ended_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    std::fs::write(directory.join("e/e.lsc"), ENDED_E.replace("  let i = 0\n", "  let i = 0\n\n")).unwrap();
    let moved = step(&directory);
    assert!(moved.on.status.success(), "{}", text(&moved.on.stderr));
    assert!(moved.misses.contains(&"e".to_string()), "e was kept with its lines moved: {:?}", moved.hits);
    assert!(moved.hits.contains(&"z".to_string()), "z missed: {:?}", moved.misses);
}

/// The Nov 26 incident's shape (two programs of a deployer seam, then
/// the deployer): two programs over one cache whose
/// roots differ in what they append past the slots. The first root's call
/// of a rest parameter takes its list literal in a section before m's (the
/// check's start makes them: typer_spreads.lsc, `restListParts`), the
/// second's does not, so m's own rest list sits a granule lower in the
/// second program. m's content leaves a rest list's id out under
/// declaration keys, so its kept job from the first program is read in the
/// second; it types that list by its id there, and each such id must be
/// moved by m's section's own move, not the slots' end's, or its types land
/// on another node (a package's lsc/sha256: one type off by 256). Under
/// `verify` with jobs, the second build must either move those ids by their
/// section or miss m, never merge it otherwise than checking it again, and
/// its bytes must be a build's without the cache.
#[test]
fn a_kept_check_read_in_a_program_whose_earlier_sections_differ_moves_its_ids_by_section() {
    let directory = scratch("past-slot-sections-across");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn listed(...xs: List<int>) -> int:\n  xs.length()\n\npub fn f() -> int:\n  listed(1, 2, 3)\n\npub fn s() -> int:\n  3\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("seam.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(m.listed(4, 5), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("deployer.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(2, saturate))\n",
    )
    .unwrap();
    let off = build_at(&directory, "off", &[], "deployer.lsc");
    assert!(off.status.success(), "{}", text(&off.stderr));
    let off_bytes = std::fs::read(directory.join("out-off/out")).unwrap();
    let first = build_at(&directory, "kept@x", &[], "seam.lsc");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = build_at(&directory, "jobs@x", &[], "deployer.lsc");
    assert!(second.status.success(), "the second program under verify: {}", text(&second.stderr));
    // Before the fix, m's kept check was read in the second program with its
    // rest list's id where the first had it, and `verify` failed: "the kept
    // check of m differs from checking it again". Now it is moved by its
    // section, or, where it cannot be, missed.
    assert!(
        !text(&second.stderr).contains("differs from checking it again"),
        "a kept check of m differs: {}",
        text(&second.stderr)
    );
    // m's outcome: a hit. Its content writes an id in a section appended
    // past the slots by the section and its place there (check_state.lsc,
    // `csPutNode`'s tag 4), so the second program's lower rest list keys
    // as the first's, and the merge moves the id by that section. This
    // build is under `verify` with jobs, which checks every function again
    // and compares the whole state after the loop, so the hit is the
    // checked state, and its bytes are a build's without the cache.
    assert!(
        text(&second.stderr).lines().any(|line| line == "lsc build: check hit m"),
        "m did not hit: {}",
        text(&second.stderr)
    );
    assert_eq!(printed(&second), printed(&off), "the second program printed otherwise");
    let bytes = std::fs::read(directory.join("out-jobs@x/out")).unwrap();
    assert!(bytes == off_bytes, "the check cache gave other bytes: {}", text(&second.stderr));
}

/// The start's, the contents' and the end's parts, by name in their order,
/// as the `check cache:` line (`checkPartsSaid`) and `--timings` give them
/// (check_cache.lsc, `checkLinkedKept`).
const CHECK_START_PARTS: [&str; 15] = [
    "rest keys",
    "refusals",
    "spreads",
    "rest lists",
    "rest verify",
    "expansion",
    "expanded",
    "env",
    "types",
    "computed",
    "typer",
    "catalog",
    "return",
    "rest store",
    "reasons",
];
const CHECK_CONTENTS_PARTS: [&str; 12] = [
    "runs",
    "groups",
    "digest keys",
    "digests",
    "digest store",
    "reasons",
    "names",
    "reach",
    "join",
    "module keys",
    "run contents",
    "other",
];
const CHECK_END_PARTS: [&str; 11] = [
    "state",
    "caches joined",
    "pack",
    "uses keys",
    "waits",
    "call rules",
    "uses walk",
    "end rest",
    "module uses",
    "end facts",
    "other",
];

/// A phase of the check's pool, its milliseconds and its parts with theirs.
type CheckPhaseParts = (String, u64, Vec<(String, u64)>);

/// The parts of a `check cache:` line's `start`, `contents` and `end`
/// (check_cache.lsc, `checkPartsSaid`), each list by name in its order and
/// summing to its part's milliseconds.
fn check_cache_parts(stderr: &str) -> Vec<CheckPhaseParts> {
    let line = stderr
        .lines()
        .find(|line| line.starts_with("lsc build: check cache: ") && line.contains(" hits, "))
        .unwrap_or_else(|| panic!("no check cache line: {stderr}"));
    let pair = |item: &str| -> (String, u64) {
        let item = item.strip_suffix(" ms").unwrap_or_else(|| panic!("no ms in {item:?}: {line}"));
        let (name, ms) = item.rsplit_once(' ').unwrap_or_else(|| panic!("no number in {item:?}: {line}"));
        (name.to_string(), ms.parse().unwrap_or_else(|_| panic!("{item:?}: {line}")))
    };
    let segments: Vec<&str> = line.split("; ").collect();
    let top = segments
        .iter()
        .find(|s| s.starts_with("start ") && s.contains(", layout "))
        .unwrap_or_else(|| panic!("no phases: {line}"));
    let phases: Vec<(String, u64)> =
        top.split(", ").filter(|s| s.ends_with(" ms") && !s.contains(" of ")).map(pair).collect();
    let mut out = Vec::new();
    for part in ["start", "contents", "end"] {
        let ms = phases.iter().find(|(n, _)| n == part).unwrap_or_else(|| panic!("no {part}: {line}")).1;
        let label = format!("{part} parts: ");
        let list = segments
            .iter()
            .find_map(|s| s.strip_prefix(label.as_str()))
            .unwrap_or_else(|| panic!("no {part} parts: {line}"));
        out.push((part.to_string(), ms, list.split(", ").map(pair).collect()));
    }
    out
}

/// The check's fixed pool (its start, contents
/// and end) split into parts on the `check cache:` line, and, under
/// `LSC_CHECK_REUSE_REASONS=items`, why the check digest reuse and the rest
/// list reuse find nothing for a module that another program over the same
/// cache holds. The two programs of the Nov 26 test above share m; the
/// second's packs are keyed by its own lsc and module list
/// (check_digest_reuse.lsc, `checkDigestPackKey`; rest_reuse.lsc,
/// `restPackKey`), so m's group and lists say "no pack for this program",
/// and a second build of the same program reuses both. Neither the parts
/// nor the reasons change the bytes.
#[test]
fn the_check_cache_line_splits_its_pool_and_a_second_program_says_why_nothing_is_reused() {
    let directory = scratch("reuse-reasons");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn listed(...xs: List<int>) -> int:\n  xs.length()\n\npub fn f() -> int:\n  listed(1, 2, 3)\n\npub fn s() -> int:\n  3\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("seam.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(m.listed(4, 5), saturate))\n",
    )
    .unwrap();
    // The second program with `n` in its root: an edit of the root alone,
    // so a build again misses the whole-build cache and checks, while m's
    // link, and so its reuse keys, stay as they were. Its bytes as a build
    // without the check cache gives them.
    let deployer = |n: u32| -> (Output, Vec<u8>) {
        std::fs::write(
            directory.join("deployer.lsc"),
            format!("import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add({n}, saturate))\n"),
        )
        .unwrap();
        let off = build_at(&directory, "off", &[], "deployer.lsc");
        assert!(off.status.success(), "{}", text(&off.stderr));
        let bytes = std::fs::read(directory.join("out-off/out")).unwrap();
        (off, bytes)
    };
    let (off, off_bytes) = deployer(2);
    let parts_hold = |o: &Output, what: &str| {
        let err = text(&o.stderr);
        for (part, ms, list) in check_cache_parts(&err) {
            let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
            let wanted: &[&str] = match part.as_str() {
                "start" => &CHECK_START_PARTS,
                "contents" => &CHECK_CONTENTS_PARTS,
                _ => &CHECK_END_PARTS,
            };
            assert_eq!(names, wanted, "{what}: the {part} parts' names: {err}");
            let sum: u64 = list.iter().map(|(_, ms)| ms).sum();
            assert_eq!(sum, ms, "{what}: the {part} parts do not sum to {part}: {err}");
        }
    };
    let reason_of = |o: &Output, item: &str| -> String {
        let prefix = format!("lsc build: check reuse reason: {item}: ");
        let err = text(&o.stderr);
        err.lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("no reason for {item}: {err}"))
            .to_string()
    };
    let counts_line = |o: &Output, which: &str| -> String {
        let prefix = format!("lsc build: check reuse reasons: {which} reuse ");
        let err = text(&o.stderr);
        err.lines()
            .find(|line| line.starts_with(prefix.as_str()))
            .unwrap_or_else(|| panic!("no {which} reasons line: {err}"))
            .to_string()
    };
    let first = build_at(&directory, "reasons@x", &[], "seam.lsc");
    assert!(first.status.success(), "{}", text(&first.stderr));
    parts_hold(&first, "the first program");
    // The second program over the same cache: m is the first's, but its
    // packs are the first's program's.
    let second = build_at(&directory, "reasons@x", &[], "deployer.lsc");
    assert!(second.status.success(), "{}", text(&second.stderr));
    parts_hold(&second, "the second program");
    assert_eq!(reason_of(&second, "digest m group 0"), "no pack for this program");
    assert_eq!(reason_of(&second, "rest m"), "no pack for this program");
    let digest_counts = counts_line(&second, "digest");
    assert!(digest_counts.contains(" no pack for this program"), "{digest_counts}");
    assert!(!digest_counts.contains(" reused"), "{digest_counts}");
    let rest_counts = counts_line(&second, "rest");
    assert!(rest_counts.starts_with("lsc build: check reuse reasons: rest reuse on, "), "{rest_counts}");
    assert!(rest_counts.contains(" no pack for this program"), "{rest_counts}");
    assert_eq!(printed(&second), printed(&off), "the second program printed otherwise");
    let bytes = std::fs::read(directory.join("out-reasons@x/out")).unwrap();
    assert!(bytes == off_bytes, "the reasons log gave other bytes: {}", text(&second.stderr));
    // The same program again, its root edited: its own packs, so m's group
    // and lists are reused.
    let (_, off_bytes) = deployer(7);
    let again = build_at(&directory, "reasons@x", &[], "deployer.lsc");
    assert!(again.status.success(), "{}", text(&again.stderr));
    parts_hold(&again, "the second program again");
    assert_eq!(reason_of(&again, "digest m group 0"), "reused");
    assert_eq!(reason_of(&again, "rest m"), "kept");
    let bytes = std::fs::read(directory.join("out-reasons@x/out")).unwrap();
    assert!(bytes == off_bytes, "the reasons log gave other bytes: {}", text(&again.stderr));
    // `count`: each reuse's counts line, and no item's line.
    let (_, off_bytes) = deployer(8);
    let counted = build_at(&directory, "reasonscount@x", &[], "deployer.lsc");
    assert!(counted.status.success(), "{}", text(&counted.stderr));
    let digest_counts = counts_line(&counted, "digest");
    assert!(digest_counts.contains(" reused"), "{digest_counts}");
    let rest_counts = counts_line(&counted, "rest");
    assert!(rest_counts.contains(" kept"), "{rest_counts}");
    assert!(
        !text(&counted.stderr).contains("lsc build: check reuse reason: "),
        "count gave item lines: {}",
        text(&counted.stderr)
    );
    parts_hold(&counted, "the reasons counted");
    let bytes = std::fs::read(directory.join("out-reasonscount@x/out")).unwrap();
    assert!(bytes == off_bytes, "the reasons counts gave other bytes: {}", text(&counted.stderr));
    // Unset, no reason is said, and the line still has its parts.
    let (_, off_bytes) = deployer(9);
    let quiet = build_at(&directory, "reasonsoff@x", &[], "deployer.lsc");
    assert!(quiet.status.success(), "{}", text(&quiet.stderr));
    assert!(!text(&quiet.stderr).contains("check reuse reason"), "{}", text(&quiet.stderr));
    parts_hold(&quiet, "the reasons off");
    let bytes = std::fs::read(directory.join("out-reasonsoff@x/out")).unwrap();
    assert!(bytes == off_bytes, "the parts gave other bytes: {}", text(&quiet.stderr));
}

/// Two programs that hold the same module m and differ only in their roots,
/// the second's with a function of its own that waits, so D(first) differs
/// in the typer's `body_waits` and `wait_sites`, and m's chained key misses: m's kept job, kept by the first program,
/// merges in the second, whose own kept-job key (`FirstDigest.d_jobs`)
/// leaves that table out. Then the same under `verify` with jobs; and under
/// `LSC_CHECK_ACROSS=off`, its kill switch, it does not merge. Each time
/// the second program's bytes are a build's without the cache.
#[test]
fn a_kept_job_of_one_program_merges_in_another_that_holds_its_module() {
    let directory = scratch("across-programs");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import m\n\nfn shout[log, fs]() -> int:\n  log(\"other\")\n  _ <= fs.exists(\".\")\n  1\n\nfn main[log, fs]():\n  log(m.f().add(m.s(), saturate))\n  k <= shout()\n  log(k)\n",
    )
    .unwrap();
    let off = build_at(&directory, "off", &[], "other.lsc");
    assert!(off.status.success(), "{}", text(&off.stderr));
    let off_bytes = std::fs::read(directory.join("out-off/out")).unwrap();
    for (cache, other_way) in [("x", "kept-mkoff@x"), ("y", "jobs-mkoff@y"), ("z", "acrossoff-mkoff@z")] {
        let first_way =
            if cache == "z" { "acrossoff-mkoff@z".to_string() } else { format!("kept-mkoff@{cache}") };
        let first = build_at(&directory, &first_way, &[], "main.lsc");
        assert!(first.status.success(), "{}", text(&first.stderr));
        let other = build_at(&directory, other_way, &[], "other.lsc");
        assert!(other.status.success(), "{other_way}: {}", text(&other.stderr));
        // The premise (under `LSC_MODULE_KEYS=off`): the two programs' D(first)
        // differ in the typer's part, which holds `body_waits` and `wait_sites`.
        let typer_part = |o: &Output| typer_word(&first_digest(o));
        assert_ne!(
            typer_part(&first),
            typer_part(&other),
            "{other_way}: the roots' D(first) typer parts are the same"
        );
        assert_eq!(printed(&other), printed(&off), "{other_way} printed otherwise");
        let bytes = std::fs::read(directory.join(format!("out-{other_way}/out"))).unwrap();
        assert!(bytes == off_bytes, "{other_way}: the check cache gave other bytes: {}", text(&other.stderr));
        if other_way == "acrossoff-mkoff@z" {
            assert!(
                !text(&other.stderr).contains("its kept job merged"),
                "LSC_CHECK_ACROSS=off merged another program's kept job: {}",
                text(&other.stderr)
            );
            assert!(
                text(&other.stderr).contains("lsc build: check across programs: LSC_CHECK_ACROSS=off"),
                "the switch is not logged: {}",
                text(&other.stderr)
            );
        }
        if other_way == "kept-mkoff@x" {
            assert!(
                text(&other.stderr).contains("lsc build: check hit m: its kept job merged"),
                "m's kept job from main.lsc did not merge in other.lsc: {}",
                text(&other.stderr)
            );
        }
    }
}

/// The position rule for the kept-job key
/// (check_cache.lsc, `checkJobKey`): one module at two positions in two
/// programs keys its kept job alike. In main.lsc m is the only module;
/// other.lsc also imports `aaa`, which sorts and loads before m, so m sits at
/// another module index, node base and first line there (the premise, read
/// from each build's `modules at` line). The two roots' D differ, so m's
/// chained run key misses in other.lsc, and its hit is the kept job from
/// main.lsc merged: "check hit m: its kept job merged". Its bytes are a
/// build's without the cache.
#[test]
fn a_kept_job_is_a_hit_where_its_module_sits_elsewhere_in_another_program() {
    let directory = scratch("across-positions");
    for (module, body) in [
        ("m", "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n"),
        (
            "aaa",
            "pub fn pad() -> int:\n  let n = 0\n  now n = n.add(1, saturate)\n  now n = n.add(2, saturate)\n  n\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import aaa\nimport m\n\nfn main[log]():\n  log(aaa.pad())\n  log(m.f().add(m.s(), saturate))\n",
    )
    .unwrap();
    let off = build_at(&directory, "off", &[], "other.lsc");
    assert!(off.status.success(), "{}", text(&off.stderr));
    let off_bytes = std::fs::read(directory.join("out-off/out")).unwrap();
    let first = build_at(&directory, "kept@x", &[], "main.lsc");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let other = build_at(&directory, "kept@x", &[], "other.lsc");
    let err = text(&other.stderr);
    assert!(other.status.success(), "{err}");
    // The premise: m, the last module of each, sits at another index, base
    // and first line in other.lsc.
    let lines_of = |o: &Output| -> Vec<u64> {
        let line = module_bases(o);
        let rest = line.split(", lines ").nth(1).unwrap_or("");
        rest.split_whitespace().filter_map(|w| w.parse().ok()).collect()
    };
    let (bases_main, bases_other) = (bases_of(&first), bases_of(&other));
    let (lines_main, lines_other) = (lines_of(&first), lines_of(&other));
    assert_eq!(bases_main.len(), 2, "main.lsc and m: {}", module_bases(&first));
    assert_eq!(bases_other.len(), 3, "other.lsc, aaa and m: {}", module_bases(&other));
    assert_ne!(
        bases_main.last(),
        bases_other.last(),
        "m's base did not move, so the test shows nothing: {bases_main:?} {bases_other:?}"
    );
    assert_eq!(lines_main.len(), 2, "main.lsc and m: {}", module_bases(&first));
    assert_eq!(lines_other.len(), 3, "other.lsc, aaa and m: {}", module_bases(&other));
    assert_ne!(
        lines_main.last(),
        lines_other.last(),
        "m's first line did not move, so the test shows nothing: {lines_main:?} {lines_other:?}"
    );
    assert!(err.lines().any(|line| line.starts_with("lsc build: check miss aaa")), "aaa was not new: {err}");
    let hit: Vec<&str> = err.lines().filter(|line| line.starts_with("lsc build: check hit m")).collect();
    assert!(
        hit.contains(&"lsc build: check hit m: its kept job merged"),
        "m's kept job from main.lsc did not merge in other.lsc, where m sits elsewhere: {err}"
    );
    assert_eq!(printed(&other), printed(&off), "other.lsc printed otherwise");
    let bytes = std::fs::read(directory.join("out-kept@x/out")).unwrap();
    assert!(bytes == off_bytes, "the check cache gave other bytes: {err}");
}

/// A kept job read a callee's wait bit, which its key leaves out: where
/// that bit is otherwise at the next build (n's `g` now waits), its merge
/// is refused as a read of a start table that differs, and m is
/// checked again, so it reports the call's missing wait as a build without
/// the cache does. `step_ways` checks on, verify with jobs and off agree.
#[test]
fn a_kept_job_whose_callee_now_waits_is_refused() {
    let directory = scratch("kept-wait-bit");
    for (m, body) in [
        ("n", "pub fn g[log]() -> int:\n  1\n"),
        ("m", "import n\n\npub fn f[log]() -> int:\n  n.g()\n\npub fn s() -> int:\n  2\n"),
    ] {
        std::fs::create_dir_all(directory.join(m)).unwrap();
        std::fs::write(directory.join(format!("{m}/{m}.lsc")), body).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate))\n",
    )
    .unwrap();
    let cold = step_ways(&directory, "kept-mkoff", "jobs-mkoff", &[]);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let cold_on = build_at(&directory, "keyson", &[], "main.lsc");
    assert!(cold_on.status.success(), "{}", text(&cold_on.stderr));
    // A log line never waits, so g waits on a channel.
    std::fs::write(
        directory.join("n/n.lsc"),
        "pub fn g[log]() -> int:\n  log(\"g\")\n  ch = Channel<int>(capacity: 1)\n  _ <= ch.send(1)\n  _ <= ch.receive()\n  1\n",
    )
    .unwrap();
    // Under `LSC_MODULE_KEYS=off`, m's kept job key omits n.g's wait bit, so
    // the merge is refused via C3 and m is checked again.
    let waits = step_ways(&directory, "kept-mkoff", "jobs-mkoff", &[]);
    assert!(!waits.on.status.success(), "a plain call of a waiting g built: {}", text(&waits.on.stderr));
    assert!(
        text(&waits.on.stderr).contains("a read of a start table that differs (C3)"),
        "m's kept job was not refused for g's wait bit: {}",
        text(&waits.on.stderr)
    );
    // Under `LSC_MODULE_KEYS=on`, m's module key already folds n.g's wait bit,
    // so m misses cleanly and reports the same wait error.
    let waits_on = build_at(&directory, "keyson", &[], "main.lsc");
    assert!(
        !waits_on.status.success(),
        "a plain call of a waiting g built under LSC_MODULE_KEYS=on: {}",
        text(&waits_on.stderr)
    );
    assert!(
        text(&waits_on.stderr).contains("lsc build: check miss m"),
        "m did not miss under LSC_MODULE_KEYS=on: {}",
        text(&waits_on.stderr)
    );
}

/// Two modules edited one after another start the workers (a miss after
/// a miss), and the runs after them whose kept jobs are in the cache are
/// not queued: each merges its kept job at its turn, so no worker checks it
/// for nothing (`checkKeptAhead`). `step_ways` checks on, verify with jobs
/// and off agree.
#[test]
fn runs_with_a_kept_job_are_not_queued_for_the_workers() {
    let directory = scratch("kept-not-queued");
    for (m, body) in [
        ("a", "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  2\n"),
        ("a2", "pub fn g() -> int:\n  3\n\npub fn t() -> int:\n  4\n"),
        ("b", "pub fn h() -> int:\n  5\n\npub fn u() -> int:\n  6\n"),
        ("c", "pub fn k() -> int:\n  7\n\npub fn w() -> int:\n  8\n"),
    ] {
        std::fs::create_dir_all(directory.join(m)).unwrap();
        std::fs::write(directory.join(format!("{m}/{m}.lsc")), body).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport a2\nimport b\nimport c\n\nfn main[log]():\n  log(a.f().add(a2.g(), saturate).add(b.h(), saturate).add(c.k(), saturate))\n",
    )
    .unwrap();
    let cold = step_ways(&directory, "kept", "jobs", &[]);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    // A closure in a and in a2 moves their cross digests, so b's and c's
    // chained keys miss and their kept jobs are read.
    for (m, body) in [
        ("a", "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n"),
        (
            "a2",
            "pub fn g() -> int:\n  3\n\npub fn t() -> int:\n  [4].map(x => x.add(1, saturate)).length()\n",
        ),
    ] {
        std::fs::write(directory.join(format!("{m}/{m}.lsc")), body).unwrap();
    }
    let edited = step_ways(&directory, "kept", "jobs", &[]);
    assert!(edited.on.status.success(), "{}", text(&edited.on.stderr));
    let log = text(&edited.on.stderr);
    assert!(log.contains("lsc build: check hit b: its kept job merged"), "b's kept job did not merge: {log}");
    assert!(log.contains("lsc build: check hit c: its kept job merged"), "c's kept job did not merge: {log}");
    assert!(
        log.lines().any(|line| line == "lsc build: check jobs: 2 runs with a kept job not queued"),
        "b and c were not both left out of the workers' queue: {log}"
    );
    // A run left out whose kept job is refused at its turn is checked
    // serially, under its own reason, and the build ends with the bytes a
    // cache-off build gives. The refusal comes from the test hook: no
    // valid program reaches one there now. The edit moves a2 again, so b's
    // and c's chained keys miss and their kept jobs are read.
    std::fs::write(
        directory.join("a2/a2.lsc"),
        "pub fn g() -> int:\n  3\n\npub fn t() -> int:\n  [5].map(x => x.add(2, saturate)).length()\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("a/a.lsc"),
        "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  [3].map(x => x.add(1, saturate)).length()\n",
    )
    .unwrap();
    let off = build_with(&directory, "off", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    let refused = build_with(&directory, "refuse-b@kept", &[]);
    assert!(refused.status.success(), "{}", text(&refused.stderr));
    let refused_log = text(&refused.stderr);
    assert!(
        refused_log.contains("runs with a kept job not queued"),
        "nothing was left out of the queue: {refused_log}"
    );
    assert!(
        refused_log.contains("1 a kept job found ahead, then refused"),
        "b was not checked under its own reason: {refused_log}"
    );
    let bytes = |way: &str| std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    assert!(bytes("refuse-b@kept") == bytes("off"), "other bytes after the refusal");
}

/// A module added, with kept jobs. Adding a slot moves the slots' end,
/// so every node past the slots moves, such as b's accessor closure
/// (`.n`), while b's own ids stay. Under `LSC_CHECK_RELOCATE` D holds
/// neither the module count nor the past-slot count, so b's kept job,
/// which holds its ids as they were, would merge stale ids without moves:
/// a large program built with a false error ("found no label for field", Nov 26) and
/// verify refused the job. A job's entry now holds its regions
/// (`csPutRegions`) and its read moves its ids (`checkJobRead`), so b's job
/// is read and merged through the moves. `step_ways` checks on, verify with
/// jobs and off agree, and b's kept job merged.
#[test]
fn a_module_added_with_kept_jobs_merges_alike() {
    let directory = scratch("module-add-jobs");
    move_program(&directory);
    // c follows b, so b's run is not the program's last (whose last
    // function the loop checks on its own) before or after the add.
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(
        directory.join("c/c.lsc"),
        "pub fn closing() -> int:\n  9\n\npub fn spare() -> int:\n  10\n",
    )
    .unwrap();
    let main = format!("{}  log(c.closing())\n", MOVE_MAIN.replace("import b\n", "import b\nimport c\n"));
    std::fs::write(directory.join("main.lsc"), &main).unwrap();
    let cold = step_ways(&directory, "kept", "jobs", &[]);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    // a imports the new module, which the loader places last, after c.
    std::fs::create_dir_all(directory.join("aa")).unwrap();
    std::fs::write(
        directory.join("aa/aa.lsc"),
        "pub fn early() -> int:\n  7\n\npub fn later() -> int:\n  8\n",
    )
    .unwrap();
    // Its new function holds a closure, which a's cross digest holds
    // (`csPutCross`), so b's chained key misses and its kept job is read.
    std::fs::write(directory.join("a/a.lsc"), format!("import aa\n\n{MOVE_A}\nfn third() -> int:\n  [aa.early()].map(x => x.add(1, saturate)).length()\n")).unwrap();
    let added = step_ways(&directory, "kept", "jobs", &[]);
    assert!(added.on.status.success(), "{}", text(&added.on.stderr));
    let (before, after) = (bases_of(&cold.on), bases_of(&added.on));
    assert_eq!(after.len(), before.len() + 1, "no module added: {before:?} {after:?}");
    assert_eq!(&after[..before.len()], &before[..], "a module before b moved, so the test shows nothing new");
    assert!(
        text(&added.on.stderr).contains("lsc build: check hit b: its kept job merged"),
        "b's kept job did not merge after the add: {}",
        text(&added.on.stderr)
    );
}

/// A module removed before the others shifts
/// every later module's index and first node. D(first) holds nodes (the
/// start's operators and externs) by where they sit, and under
/// `LSC_CHECK_RELOCATE` a relative node id names its module by prefix
/// (`CheckLayout.prefixes`), so D stays; by index it moves, and every run
/// misses (a large program, Nov 26: 0 of 238 by index against 139 of 238 by prefix
/// on a module add). The runs after the edited root still miss through
/// its cross digest (the PR file names that limit); `step` checks on,
/// verify and off agree.
#[test]
fn a_module_removed_before_others_keeps_d() {
    let directory = scratch("module-remove");
    move_program(&directory);
    std::fs::create_dir_all(directory.join("a0")).unwrap();
    std::fs::write(directory.join("a0/a0.lsc"), "pub fn zero() -> int:\n  0\n\npub fn none() -> int:\n  1\n")
        .unwrap();
    // b holds an `@op` function, which D(first) holds by where it sits
    // (`checkFirstPart`'s `start.ops`).
    std::fs::write(
        directory.join("b/b.lsc"),
        format!("{MOVE_B}\n/// Count the tallies.\n/// when: You show a total.\n@op(scope: \"tallies:read\")\npub fn tallied(count: int in 0..1000) -> int:\n  count + 1\n"),
    )
    .unwrap();
    let scoped =
        MOVE_MAIN.replace("\nfn main", "\nscopes:\n  Scope(\"tallies:read\", class: read)\n\nfn main");
    // The removed call is `log.info`, not a bare `log`: the linker gives
    // each bare `log(x)` its `log.info` receiver as a node past the slots
    // (`Linker.expr`), which the D line counts, so removing one would move
    // the line's count though not D.
    let main = format!("import a0\n{scoped}  log.info(a0.zero())\n  log(b.tallied(2))\n");
    std::fs::write(directory.join("main.lsc"), &main).unwrap();
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    // a0 goes: main loses its import and its call; a and b move down.
    std::fs::remove_dir_all(directory.join("a0")).unwrap();
    std::fs::write(directory.join("main.lsc"), format!("{scoped}  log(b.tallied(2))\n")).unwrap();
    let removed = step(&directory);
    assert!(removed.on.status.success(), "{}", text(&removed.on.stderr));
    let (before, after) = (bases_of(&cold.on), bases_of(&removed.on));
    assert_eq!(after.len() + 1, before.len(), "no module removed: {before:?} {after:?}");
    assert_eq!(first_digest(&removed.on), first_digest(&cold.on), "the removed module moved D(first)");
}

/// The last module grown past its slot moves the slots' end, and with it
/// every node past the slots, b's field default's value among them, while
/// every module's first node stays. A kept job's read moves its past-slot
/// ids as the slots' end moved (`csMapNode`, `checkJobRead`), so b's job
/// merges with its ids moved rather than stale. a's new closure moves its
/// cross digest, so b reads its kept job, and it merged.
#[test]
fn the_last_module_grown_with_kept_jobs_merges_alike() {
    let directory = scratch("grow-last-jobs");
    move_program(&directory);
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(
        directory.join("c/c.lsc"),
        "pub fn closing() -> int:\n  9\n\npub fn spare() -> int:\n  10\n",
    )
    .unwrap();
    let main = format!("{}  log(c.closing())\n", MOVE_MAIN.replace("import b\n", "import b\nimport c\n"));
    std::fs::write(directory.join("main.lsc"), &main).unwrap();
    let cold = step_ways(&directory, "kept", "jobs", &[]);
    assert!(cold.on.status.success(), "{}", text(&cold.on.stderr));
    let mut grown = String::from("pub fn closing() -> int:\n  9\n\npub fn spare() -> int:\n  10\n");
    for i in 0..300 {
        grown.push_str(&format!("\nfn grown{i}(x: int) -> int:\n  x.add({i}, saturate).sub(1, saturate)\n"));
    }
    std::fs::write(directory.join("c/c.lsc"), grown).unwrap();
    std::fs::write(
        directory.join("a/a.lsc"),
        format!("{MOVE_A}\nfn third() -> int:\n  [1].map(x => x.add(1, saturate)).length()\n"),
    )
    .unwrap();
    let after = step_ways(&directory, "kept", "jobs", &[]);
    assert!(after.on.status.success(), "{}", text(&after.on.stderr));
    let (b0, b1) = (bases_of(&cold.on), bases_of(&after.on));
    assert_eq!(b0, b1, "a module's first node moved, so the test shows nothing new: {b0:?} {b1:?}");
    assert!(
        text(&after.on.stderr).contains("lsc build: check hit b: its kept job merged"),
        "b's kept job did not merge after the growth: {}",
        text(&after.on.stderr)
    );
}

/// A value of `LSC_CHECK_DECL_KEYS` that is not a mode is refused.
#[test]
fn a_declaration_keys_mode_that_is_not_one_is_refused() {
    let directory = scratch("declkeysmode");
    decl_program(&directory);
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_DECL_KEYS", "kept")
        .args(["build", "main.lsc", "-o", "out"]);
    let output = output_of(&mut command);
    assert!(!output.status.success());
    assert!(
        text(&output.stderr)
            .contains("error: LSC_CHECK_DECL_KEYS=kept is not a mode of lsc's declaration keys"),
        "{}",
        text(&output.stderr)
    );
}

/// A build of the stops program in the `on` way's cache, with
/// `LSC_CHECK_END_PACK` set to `pack` and `LSC_CHECK_END_KEPT` to `kept`.
fn pack_build(directory: &Path, pack: &str, kept: &str) -> Output {
    pack_build_in(directory, &directory.join("cache-on"), pack, kept, "")
}

/// `pack_build` in the cache `cache`, with `test_verify` as
/// `LSC_TEST_CHECK_VERIFY` where it is not "".
fn pack_build_in(directory: &Path, cache: &Path, pack: &str, kept: &str, test_verify: &str) -> Output {
    pack_build_vars(directory, cache, pack, kept, test_verify, &[])
}

/// `pack_build_in` with `vars` set too, as `LSC_MODULE_KEYS`.
fn pack_build_vars(
    directory: &Path,
    cache: &Path,
    pack: &str,
    kept: &str,
    test_verify: &str,
    vars: &[(&str, &str)],
) -> Output {
    std::fs::create_dir_all(directory.join("out-pack")).unwrap();
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_END_PACK", pack)
        .env("LSC_CHECK_END_KEPT", kept)
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .args(["build", "main.lsc", "-o", "out-pack/out"]);
    if !test_verify.is_empty() {
        command.env("LSC_TEST_CHECK_VERIFY", test_verify);
    }
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(&mut command)
}

/// The pack part of a build's `check end facts` line: "off", or its
/// counts (held, from entries, kept again), without its times.
fn pack_said(output: &Output) -> String {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find(|line| line.starts_with("lsc build: check end facts: "))
        .unwrap_or_else(|| panic!("no check end facts line: {err}"));
    let after = line.split("; pack ").nth(1).unwrap_or_else(|| panic!("no pack in: {line}"));
    if after.starts_with("off") {
        return "off".to_string();
    }
    after.split(", ").take(3).collect::<Vec<_>>().join(", ")
}

/// The files under `directory` whose bytes hold `needle`.
fn files_holding(directory: &Path, needle: &[u8]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![directory.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if std::fs::read(&path).is_ok_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
            {
                found.push(path);
            }
        }
    }
    found
}

/// The check end's pack (check_stops.lsc, `checkStopsPackKind`): a second
/// build reads every module's facts from it, not from their entries, and
/// `LSC_CHECK_END_KEPT=verify` finds them the same as making them again; a
/// torn pack is read from the entries instead, and kept again whole;
/// `LSC_CHECK_END_PACK=off` reads and keeps no pack; a misspelt value is
/// refused.
#[test]
fn the_check_ends_pack_is_read_whole_falls_back_when_torn_and_is_off_when_switched_off() {
    let directory = scratch("stops-pack");
    stops_program(&directory);
    // The first build has no pack: every module is made, and the pack kept.
    let first = pack_build(&directory, "on", "on");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let modules = end_kept_count(&first);
    assert!(modules >= 3, "{}", text(&first.stderr));
    assert_eq!(pack_said(&first), format!("0 held, {modules} from entries, {modules} kept again"));
    // An edit of main.lsc: the others' facts come from the pack; main.lsc's
    // key moved, so the pack lacks it, and its entry is looked up (a miss).
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
    let second = pack_build(&directory, "on", "on");
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert_eq!(pack_said(&second), format!("{} held, 1 from entries, {modules} kept again", modules - 1));
    assert_eq!(end_kept_count(&second), 1, "{}", text(&second.stderr));
    // `verify` reads them from the pack too, and finds them the same.
    edit(&directory, "main.lsc", "fn spare() -> int:\n  1\n", "fn spare() -> int:\n  2\n");
    let verified = pack_build(&directory, "on", "verify");
    assert!(verified.status.success(), "{}", text(&verified.stderr));
    assert!(
        pack_said(&verified).starts_with(&format!("{} held, 1 from entries", modules - 1)),
        "{}",
        text(&verified.stderr)
    );
    // A fact taken from the pack and made to differ fails `verify`.
    edit(&directory, "main.lsc", "fn spare() -> int:\n  2\n", "fn spare() -> int:\n  9\n");
    let differs = pack_build_in(&directory, &directory.join("cache-on"), "on", "verify", "end:mid");
    assert!(!differs.status.success(), "a differing fact from the pack passed: {}", text(&differs.stderr));
    assert!(text(&differs.stderr).contains("` differ from making them again"), "{}", text(&differs.stderr));
    edit(&directory, "main.lsc", "fn spare() -> int:\n  9\n", "fn spare() -> int:\n  2\n");
    // A torn pack: no module is taken from it, each is read from its own
    // entry, and the pack is kept again whole.
    let packs = files_holding(&directory.join("cache-on"), b"check-stops-pack");
    assert!(!packs.is_empty(), "no pack in the cache");
    for path in &packs {
        let bytes = std::fs::read(path).unwrap();
        std::fs::write(path, &bytes[..bytes.len() / 2]).unwrap();
    }
    edit(&directory, "main.lsc", "fn spare() -> int:\n  2\n", "fn spare() -> int:\n  3\n");
    let torn = pack_build(&directory, "on", "on");
    assert!(torn.status.success(), "{}", text(&torn.stderr));
    assert_eq!(pack_said(&torn), format!("0 held, {modules} from entries, {modules} kept again"));
    assert_eq!(end_kept_count(&torn), 1, "{}", text(&torn.stderr));
    edit(&directory, "main.lsc", "fn spare() -> int:\n  3\n", "fn spare() -> int:\n  4\n");
    let again = pack_build(&directory, "on", "on");
    assert_eq!(pack_said(&again), format!("{} held, 1 from entries, {modules} kept again", modules - 1));
    // `off`: no pack read or kept; the entries are read as before.
    edit(&directory, "main.lsc", "fn spare() -> int:\n  4\n", "fn spare() -> int:\n  5\n");
    let off = pack_build(&directory, "off", "on");
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert_eq!(pack_said(&off), "off");
    assert_eq!(end_kept_count(&off), 1, "{}", text(&off.stderr));
    // Misspelt: refused.
    let refused = pack_build(&directory, "of", "on");
    assert!(!refused.status.success(), "{}", text(&refused.stderr));
    assert!(
        text(&refused.stderr).contains(
            "error: LSC_CHECK_END_PACK=of is not a mode of lsc's kept check end: write off or on, or leave it unset for on"
        ),
        "{}",
        text(&refused.stderr)
    );
}

/// Two programs built in turn in one cache each keep a pack of their own:
/// a third build of the first reads its modules from its
/// pack, not from their entries.
#[test]
fn two_programs_in_one_cache_keep_a_check_end_pack_each() {
    let first = scratch("stops-pack-first");
    let second = scratch("stops-pack-second");
    let cache = first.join("cache-shared");
    stops_program(&first);
    std::fs::write(second.join("main.lsc"), "fn main[log]():\n  log(\"second\\n\")\n").unwrap();
    let a = pack_build_in(&first, &cache, "on", "on", "");
    assert!(a.status.success(), "{}", text(&a.stderr));
    let modules = end_kept_count(&a);
    let b = pack_build_in(&second, &cache, "on", "on", "");
    assert!(b.status.success(), "{}", text(&b.stderr));
    edit(&first, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
    let again = pack_build_in(&first, &cache, "on", "on", "");
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(pack_said(&again), format!("{} held, 1 from entries, {modules} kept again", modules - 1));
}

/// The `check uses:` line of a build: "<kept> of <modules> modules kept
/// clean, <n> functions not walked, ...".
fn uses_said(output: &Output) -> String {
    let err = text(&output.stderr);
    err.lines()
        .find_map(|line| line.strip_prefix("lsc build: check uses: "))
        .unwrap_or_else(|| panic!("no check uses line: {err}"))
        .to_string()
}

/// The modules whose `checkUses` walks were clean are kept so in the
/// check end's pack, and a later check doesn't walk them again
/// (check_stops.lsc, `checkUsesKept`): an edit of main.lsc walks main.lsc
/// alone; an edit that leaves a task never waited in `mid` walks `mid` and
/// fails as a build without the pack does; `verify` walks every module.
#[test]
fn the_check_end_keeps_clean_uses_walks_and_walks_an_edited_module_again() {
    let directory = scratch("uses-kept");
    stops_program(&directory);
    let first = pack_build(&directory, "on", "on");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let said = uses_said(&first);
    assert!(said.starts_with("0 of "), "{said}");
    let modules: usize = said.split(" of ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
    let second = pack_build(&directory, "on", "on");
    assert!(second.status.success(), "{}", text(&second.stderr));
    let said = uses_said(&second);
    assert!(said.starts_with(&format!("{} of {modules} modules kept clean", modules - 1)), "{said}");
    assert!(skipped(&said) > 0, "{said}");
    assert!(said.ends_with("all clean"), "{said}");
    // `verify` skips none.
    edit(&directory, "main.lsc", "fn spare() -> int:\n  1\n", "fn spare() -> int:\n  2\n");
    let verified = pack_build(&directory, "on", "verify");
    assert!(verified.status.success(), "{}", text(&verified.stderr));
    assert_eq!(skipped(&uses_said(&verified)), 0, "{}", uses_said(&verified));
    // Under `verify`, a kept module whose walk, made again, is not clean
    // (`LSC_TEST_CHECK_VERIFY=uses`) fails the build.
    let differs = pack_build_in(&directory, &directory.join("cache-on"), "on", "verify", "uses");
    assert!(!differs.status.success(), "a differing kept uses verdict passed: {}", text(&differs.stderr));
    assert!(
        text(&differs.stderr).contains(&format!(
            "the kept uses verdicts of {} modules differ from walking them again",
            modules - 1
        )),
        "{}",
        text(&differs.stderr)
    );
    // A struct added to `low`: D moves, so every module's runs and uses
    // keys do, and none is kept; the build is as one without the pack.
    // (Once struct edits keep other modules' runs, the env's digest is
    // what turns their verdicts away.)
    edit(&directory, "low/low.lsc", "pub fn helper()", "pub struct Added:\n  n: int\n\npub fn helper()");
    let added = pack_build(&directory, "on", "on");
    assert!(added.status.success(), "{}", text(&added.stderr));
    assert_eq!(skipped(&uses_said(&added)), 0, "{}", uses_said(&added));
    edit(&directory, "low/low.lsc", "pub struct Added:\n  n: int\n\npub fn helper()", "pub fn helper()");
    let back = pack_build(&directory, "on", "on");
    assert!(back.status.success(), "{}", text(&back.stderr));
    // A task never waited in `mid`: `mid` is walked again, and the build
    // fails as one without the pack does.
    edit(
        &directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "fn work() -> int:\n  1\n\npub fn idle[task]():\n  h = task work()\n\npub fn relay() -> int:\n",
    );
    let failed = pack_build(&directory, "on", "on");
    let off = pack_build_in(&directory, &directory.join("cache-off-pack"), "off", "off", "");
    // Under `verify`, the real error, not a differing verdict.
    let verify_failed = pack_build(&directory, "on", "verify");
    let message = "the task is never waited";
    for (name, output) in [("on", &failed), ("off", &off), ("verify", &verify_failed)] {
        assert!(!output.status.success(), "{name}: {}", text(&output.stderr));
        assert!(text(&output.stderr).contains(message), "{name}: {}", text(&output.stderr));
        assert!(!text(&output.stderr).contains("kept uses verdicts"), "{name}: {}", text(&output.stderr));
    }
}

/// The uses verdicts of earlier builds are carried forward in the check
/// end's pack under the module keys (`LSC_MODULE_KEYS` on or verify;
/// check_stops.lsc, `checkUsesCarried`), so an A/B/A sequence keeps them:
/// A keeps its verdicts; B adds a struct to `low`, which moves every
/// module's uses key, so B keeps none and its pack holds B's; then A
/// again, with only main.lsc's body changed so the check runs, keeps every
/// module's verdict but main.lsc's, from A's carried entries. Under `off`
/// the pack holds B's verdicts alone, as before, and A's second build
/// keeps none.
#[test]
fn an_a_b_a_sequence_keeps_the_first_builds_uses_verdicts() {
    for mode in ["on", "verify", "off"] {
        let directory = scratch(&format!("uses-aba-{mode}"));
        stops_program(&directory);
        let cache = directory.join("cache-on");
        let build = || pack_build_vars(&directory, &cache, "on", "on", "", &[("LSC_MODULE_KEYS", mode)]);
        let a = build();
        assert!(a.status.success(), "{mode}: {}", text(&a.stderr));
        let said = uses_said(&a);
        let modules: usize = said.split(" of ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!(said.ends_with("all clean"), "{mode}: {said}");
        edit(&directory, "low/low.lsc", "pub fn helper()", "pub struct Added:\n  n: int\n\npub fn helper()");
        let b = build();
        assert!(b.status.success(), "{mode}: {}", text(&b.stderr));
        assert_eq!(skipped(&uses_said(&b)), 0, "{mode}: {}", uses_said(&b));
        edit(&directory, "low/low.lsc", "pub struct Added:\n  n: int\n\npub fn helper()", "pub fn helper()");
        edit(&directory, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
        let again = build();
        assert!(again.status.success(), "{mode}: {}", text(&again.stderr));
        let said = uses_said(&again);
        if mode == "off" {
            assert_eq!(uses_carried(&b), 0, "{mode}: {}", text(&b.stderr));
            assert_eq!(skipped(&said), 0, "{mode}: off carries no verdict: {said}");
        } else {
            assert!(uses_carried(&b) > 0, "{mode}: {}", text(&b.stderr));
            assert!(
                said.starts_with(&format!("{} of {modules} modules kept clean", modules - 1)),
                "{mode}: {said}"
            );
            assert!(skipped(&said) > 0, "{mode}: {said}");
        }
    }
}

/// How many uses verdicts from earlier builds a build's check end facts
/// line says its pack carried forward.
fn uses_carried(output: &Output) -> usize {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find(|line| line.starts_with("lsc build: check end facts: "))
        .unwrap_or_else(|| panic!("no check end facts line: {err}"));
    line.split(", ")
        .find_map(|part| part.strip_suffix(" carried"))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no carried count in: {line}"))
}

/// A module whose function tests a value of a three-member union by
/// `is` arms, where the value holds no task, as the CI service's
/// `cicore::sharedHostsTsc` does: its uses walk makes no union for an arm
/// (uses.lsc, `selectedBranches`), so it interns no type and is clean. Before,
/// the walk made the arm's union, `Own | Wait`, which the checker never
/// made, so every walk interned it and no module's verdict was kept.
#[test]
fn a_union_tested_by_is_arms_with_no_task_keeps_the_uses_walks_clean() {
    let directory = scratch("uses-union-arms");
    std::fs::create_dir_all(directory.join("look")).unwrap();
    std::fs::create_dir_all(directory.join("mid")).unwrap();
    std::fs::write(
        directory.join("look/look.lsc"),
        "pub struct Own {}\n\npub struct State:\n  why: str\n\npub struct Wait:\n  n: int\n\n\
         pub type Look = Own | State | Wait\n\nfn lookOf(host: str) -> Look:\n  if host == \"a\": return Own()\n  \
         if host == \"b\": return Wait(n: 1)\n  State(why: host)\n\nfn work(n: int) -> int:\n  n\n\n\
         pub fn all[task](hosts: List<str>) -> int:\n  let total = 0\n  mut tasks: List<Task<int>> = []\n  \
         for host in hosts:\n    seen = lookOf(host)\n    if seen:\n      | is Own: now tasks.push(task work(1))\n      \
         | is State: now total = total.add(seen.why.length(), saturate)\n      \
         | is Wait: now total = total.add(seen.n, saturate)\n  got <= tasks\n  for g in got:\n    \
         now total = total.add(g, saturate)\n  total\n",
    )
    .unwrap();
    std::fs::write(directory.join("mid/mid.lsc"), "pub fn relay() -> int:\n  1\n").unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import look\nimport mid\n\nfn main[task, log]():\n  t <= look.all([\"a\", \"b\", \"c\"])\n  \
         log(t.add(mid.relay(), saturate).text())\n",
    )
    .unwrap();
    let first = pack_build(&directory, "on", "on");
    assert!(first.status.success(), "{}", text(&first.stderr));
    let said = uses_said(&first);
    assert!(said.ends_with("all clean"), "{said}");
    let modules: usize = said.split(" of ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    edit(&directory, "mid/mid.lsc", "  1\n", "  2\n");
    let second = pack_build(&directory, "on", "on");
    assert!(second.status.success(), "{}", text(&second.stderr));
    let said = uses_said(&second);
    // Every module but `mid` at least (the check cutoff may keep `mid` too).
    let kept: usize = said.split(' ').next().unwrap().parse().unwrap();
    assert!(kept + 1 >= modules, "{said}");
    assert!(said.ends_with("all clean"), "{said}");
    let verified = pack_build(&directory, "on", "verify");
    assert!(verified.status.success(), "{}", text(&verified.stderr));
}

/// A module whose uses walks are never clean, as the CI service's core's
/// were before the uses walk stopped making a union for an `is` arm of a
/// value that holds no task (one of its functions, `cicore::sharedHostsTsc`,
/// interned `TscOwn | TscWait` in every walk), made so here by the test hook
/// `LSC_TEST_CHECK_VERIFY=uses-unclean:mid`: the other modules' walks are
/// clean, so their verdicts are kept and not walked again, and only the
/// batches that were not clean, `mid`'s, are walked one after another
/// (uses.lsc, `checkUsesSkipping`; check_stops.lsc, `checkUsesEntries`):
/// the `check uses:` line's count walked again is above 0 and below the
/// count walked, and the same before and after the edit. Before, no
/// module's verdict was ever kept, and every function was walked again.
#[test]
fn a_module_whose_uses_walks_are_never_clean_keeps_the_others_verdicts() {
    let directory = scratch("uses-unclean");
    stops_program(&directory);
    let build = || pack_build_in(&directory, &directory.join("cache-on"), "on", "on", "uses-unclean:mid");
    let first = build();
    assert!(first.status.success(), "{}", text(&first.stderr));
    let said = uses_said(&first);
    assert!(said.ends_with("walked one after another"), "{said}");
    let modules: usize = said.split(" of ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    // Only `mid`'s batches are walked again, not every function.
    let (again, walked) = walked_again(&said);
    assert!(again > 0 && again < walked, "{said}");
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn spare() -> int:\n  1\n\nfn main[log]():\n");
    let second = build();
    assert!(second.status.success(), "{}", text(&second.stderr));
    let said = uses_said(&second);
    // All but main.lsc, which was edited, and mid, whose walks are never clean.
    assert!(said.starts_with(&format!("{} of {modules} modules kept clean", modules - 2)), "{said}");
    assert!(skipped(&said) > 0, "{said}");
    assert!(said.ends_with("walked one after another"), "{said}");
    // `mid`'s functions alone again; the kept modules' are not walked.
    let (again_kept, walked_kept) = walked_again(&said);
    assert_eq!(again_kept, again, "{said}");
    assert!(again_kept < walked_kept, "{said}");
}

/// How many functions a `check uses:` line says were walked again one
/// after another, and of how many walked.
fn walked_again(said: &str) -> (usize, usize) {
    let words: Vec<&str> = said
        .strip_suffix(" walked one after another")
        .unwrap_or_else(|| panic!("no walk again in: {said}"))
        .rsplit(", ")
        .next()
        .unwrap()
        .split(' ')
        .collect();
    assert_eq!(words.len(), 3, "{said}");
    (words[0].parse().unwrap(), words[2].parse().unwrap())
}

/// How many functions a `check uses:` line says were not walked.
fn skipped(said: &str) -> usize {
    said.split(" modules kept clean, ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no skipped count in: {said}"))
}

/// A check's link cache line, as `lsc check`'s log prints it
/// (link_cache.lsc, `keepLinks`): the modules it read back and how many
/// it linked.
fn check_links_kept(output: &Output) -> (usize, usize) {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc check: link cache read "))
        .unwrap_or_else(|| panic!("no link cache line: {err}"));
    let words: Vec<&str> = line.split_whitespace().collect();
    let of = words.iter().position(|w| *w == "of").unwrap_or_else(|| panic!("{line}"));
    (words[of - 1].parse().unwrap(), words[of + 1].parse().unwrap())
}

/// `lsc check` keeps each module's link as `lsc build` does
/// (link_cache.lsc, `checkLinkCache`): a second check with no edit reads
/// every module's link back, and a body edit in `b` links `b` again and
/// reads the rest back. Each check prints what a check without the cache
/// prints, and `LSC_LINK_CACHE=verify` finds each kept link equal to a
/// fresh one.
#[test]
fn a_warm_check_keeps_each_modules_link() {
    let directory = scratch("check-link-kept");
    program(&directory);
    let cold = check_with(&directory, "on", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (kept, modules) = check_links_kept(&cold);
    assert_eq!(kept, 0, "{}", text(&cold.stderr));
    assert!(modules >= 3, "{}", text(&cold.stderr));
    let warm = check_with(&directory, "on", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert_eq!(check_links_kept(&warm), (modules, modules), "{}", text(&warm.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&warm), check_printed(&off));
    edit(&directory, "b/b.lsc", "\"hello\"", "\"hullo\"");
    let edited = check_with(&directory, "on", &[]);
    assert!(edited.status.success(), "{}", text(&edited.stderr));
    let (kept, again) = check_links_kept(&edited);
    assert_eq!(again, modules);
    assert!(kept >= 1 && kept < modules, "{kept} of {modules}: {}", text(&edited.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&edited), check_printed(&off));
    let verified = check_with_env(&directory, "on", &[], &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified.status.success(), "{}", text(&verified.stderr));
    assert_link_verified(&verified, "check");
}

/// `lsc check` and `lsc build` of one program compute the same json codecs
/// key, so they share one kept entry rather than overwrite each other's: a
/// check links the codecs and stores the entry, a build in the same cache
/// keeps it, and a check after keeps it too.
#[test]
fn a_check_and_a_build_share_the_json_codecs_entry() {
    let directory = scratch("check-build-codecs");
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/json\n\nstruct Point:\n  x: int\n  y: int = 2\n\nfn main[log]():\n  r = json.encode<Point>(Point(x: 1))\n  if r is str: log(r)\n",
    )
    .unwrap();
    let cold = check_with(&directory, "on", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert_eq!(check_codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    let built = build_link_mode(&directory, "on");
    assert!(built.status.success(), "{}", text(&built.stderr));
    let said = text(&built.stderr)
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: link cache codecs: "))
        .map(str::to_string);
    assert_eq!(said.as_deref(), Some("kept"), "{}", text(&built.stderr));
    let again = check_with(&directory, "on", &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(check_codecs_said(&again).as_deref(), Some("kept"), "{}", text(&again.stderr));
}

/// What a check said of the json codecs' kept link (codec_kept.lsc):
/// "kept", "linked" or "compared", or none; a linked one's reason
/// (`linked (no entry)`) is left off.
fn check_codecs_said(output: &Output) -> Option<String> {
    text(&output.stderr)
        .lines()
        .find_map(|line| line.strip_prefix("lsc check: link cache codecs: "))
        .map(|line| line.split(" (").next().unwrap_or(line).to_string())
}

/// `lsc check` keeps the json codecs' link as `lsc build` does: the first
/// check links them and stores the entry, the second keeps it, an edit to
/// an unrelated body keeps it, and a kept check prints what a check without
/// the cache prints, under `LSC_LINK_CODECS=verify` too, where it compares
/// the kept link. A field added links them again, and `off` says so in the
/// log.
#[test]
fn a_warm_check_keeps_the_json_codecs_link() {
    let directory = scratch("check-codecs-kept");
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/json\n\nstruct Point:\n  x: int\n  y: int = 2\n\nfn other() -> str:\n  \"a\"\n\nfn main[log]():\n  r = json.encode<Point>(Point(x: 1))\n  if r is str: log(r + other())\n",
    )
    .unwrap();
    let cold = check_with(&directory, "on", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert_eq!(check_codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    let warm = check_with(&directory, "on", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert_eq!(check_codecs_said(&warm).as_deref(), Some("kept"), "{}", text(&warm.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&warm), check_printed(&off));
    edit(&directory, "main.lsc", "\"a\"", "\"b\"");
    let edited = check_with(&directory, "on", &[]);
    assert!(edited.status.success(), "{}", text(&edited.stderr));
    assert_eq!(check_codecs_said(&edited).as_deref(), Some("kept"), "{}", text(&edited.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&edited), check_printed(&off));
    edit(&directory, "main.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 0\n");
    let grown = check_with(&directory, "on", &[]);
    assert_eq!(check_codecs_said(&grown).as_deref(), Some("linked"), "{}", text(&grown.stderr));
    let verified = check_with_env(&directory, "on", &[], &[("LSC_LINK_CODECS", "verify")]);
    assert!(verified.status.success(), "{}", text(&verified.stderr));
    assert_eq!(check_codecs_said(&verified).as_deref(), Some("compared"), "{}", text(&verified.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&verified), check_printed(&off));
    let disabled = check_with_env(&directory, "on", &[], &[("LSC_LINK_CODECS", "off")]);
    assert!(disabled.status.success(), "{}", text(&disabled.stderr));
    assert_eq!(check_codecs_said(&disabled).as_deref(), Some("linked"), "{}", text(&disabled.stderr));
}

/// Under `LSC_LINK_CACHE=verify`, every module's kept link was read back
/// and compared with a fresh one: the verify line's count of kept modules
/// that match is the read line's count of modules (link_cache.lsc,
/// `keepLinks`), so no module was linked fresh for want of an entry.
fn assert_link_verified(output: &Output, command: &str) {
    let err = text(&output.stderr);
    let read = err
        .lines()
        .find_map(|line| line.strip_prefix(&format!("lsc {command}: link cache read ")))
        .unwrap_or_else(|| panic!("no link cache line: {err}"));
    let words: Vec<&str> = read.split_whitespace().collect();
    let of = words.iter().position(|w| *w == "of").unwrap_or_else(|| panic!("{read}"));
    let modules: usize = words[of + 1].parse().unwrap();
    let matched: usize = err
        .lines()
        .find_map(|line| line.strip_prefix(&format!("lsc {command}: link cache verify: ")))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no link cache verify line: {err}"))
        .parse()
        .unwrap();
    assert!(modules > 0, "{err}");
    assert_eq!(matched, modules, "not every module's kept link was compared: {err}");
}

/// `lsc build` with `LSC_LINK_CACHE` set to `mode`, in the cache of
/// `check_with`'s `on`, so a build and a check share their link entries.
fn build_link_mode(directory: &Path, mode: &str) -> Output {
    std::fs::create_dir_all(directory.join("out-link")).unwrap();
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache-on"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_DECL_KEYS")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_FREE_OFF_PATH")
        .env_remove("LSC_LINK_PATCH")
        .env("LSC_LINK_CACHE", mode)
        .args(["build", "main.lsc", "-o", "out-link/out"]);
    output_of(&mut command)
}

/// A build and a check share link entries, each way round: a check after
/// a build reads back every module's link the build kept, and a build after
/// a check every one the check kept, and `LSC_LINK_CACHE=verify` compares
/// each with a fresh link (`assert_link_verified`: as many match as there
/// are modules) (the programs differ in `trap_files` and
/// `prod_test_files`, which the link does not read).
#[test]
fn a_build_and_a_check_share_each_modules_link() {
    for first_build in [true, false] {
        let directory = scratch(if first_build { "link-build-check" } else { "link-check-build" });
        program(&directory);
        if first_build {
            let built = build_link_mode(&directory, "on");
            assert!(built.status.success(), "{}", text(&built.stderr));
            let checked = check_with_env(&directory, "on", &[], &[("LSC_LINK_CACHE", "verify")]);
            assert!(checked.status.success(), "{}", text(&checked.stderr));
            assert_link_verified(&checked, "check");
        } else {
            let checked = check_with(&directory, "on", &[]);
            assert!(checked.status.success(), "{}", text(&checked.stderr));
            let built = build_link_mode(&directory, "verify");
            assert!(built.status.success(), "{}", text(&built.stderr));
            assert_link_verified(&built, "build");
        }
    }
}

/// The link entries a check stores count toward its prune
/// (`checkCommandDone`): a check that keeps every run and stores only
/// links still takes its turn at the prune, which writes the cache's
/// ledger (cache.lsc, `cachePruneDue`), and the prune keeps the links it
/// used.
#[test]
fn a_check_that_stores_only_links_still_prunes() {
    let directory = scratch("check-link-prune");
    program(&directory);
    let no_links = check_with_env(&directory, "on", &[], &[("LSC_LINK_CACHE", "off")]);
    assert!(no_links.status.success(), "{}", text(&no_links.stderr));
    let ledger = directory.join("cache-on/lsc/build/.prune-ledger");
    if ledger.exists() {
        std::fs::remove_file(&ledger).unwrap();
    }
    let links = check_with(&directory, "on", &[]);
    assert!(links.status.success(), "{}", text(&links.stderr));
    assert!(check_logged(&links, "miss").is_empty(), "a run missed: {}", text(&links.stderr));
    assert_eq!(check_links_kept(&links).0, 0, "{}", text(&links.stderr));
    let written = std::fs::read_to_string(&ledger).unwrap_or_default();
    assert!(written.starts_with("walked "), "no prune turn: {written:?}");
    let warm = check_with(&directory, "on", &[]);
    let (kept, modules) = check_links_kept(&warm);
    assert_eq!(kept, modules, "{}", text(&warm.stderr));
}

/// `lsc check --timings` prints a line for each phase of the check
/// (check_source.lsc, `checkSource` for a file with imports, `checkedLoaded`
/// for a folder, `checkLinkKept`; check_cache.lsc, `checkTimingsLines`), and
/// the modules and runs it read back; a file with no imports prints `load`
/// and `typecheck`, and so does a check whose type check fails. Given twice, or with
/// `--each`, it is refused.
/// The catalog's check runs beside the whole check start and is waited for
/// at its end (typer.lsc, `checkStartAs`, `startAfterExpansion`), but its
/// error still comes first: a program with an `@noinline` outside the
/// runtime (a catalog error) and a field of an unknown type (an error of
/// the types, checked after the expansion) gets the catalog's error, as
/// when the wait came right after the expansion, through the cache and
/// without it.
#[test]
fn the_catalogs_error_comes_before_a_later_start_error() {
    let directory = scratch("catalog-late");
    std::fs::write(
        directory.join("main.lsc"),
        "struct Holder:\n  inner: NoSuchType\n\n@noinline\nfn helper() -> int:\n  1\n\nfn main[log]():\n  log(f'${helper()}')\n",
    )
    .unwrap();
    for way in ["on", "off"] {
        let output = check_with(&directory, way, &[]);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "{way}: {err}");
        assert!(err.contains("`@noinline` goes only in the runtime's own files (runtime/)"), "{way}: {err}");
        assert!(!err.contains("NoSuchType"), "{way}: {err}");
    }
}

/// `LSC_REST_REUSE` (rest_reuse.lsc): the count
/// of modules whose rest lists a check read from the last build's, from
/// its `rest reuse: kept K of N modules` log line, or None where it wrote
/// none.
fn rest_kept(err: &str) -> Option<(usize, usize)> {
    let line = err.lines().find_map(|l| l.strip_prefix("lsc check: rest reuse: kept "))?;
    let (kept, rest) = line.split_once(" of ")?;
    let (total, _) = rest.split_once(" modules")?;
    Some((kept.parse().ok()?, total.parse().ok()?))
}

/// A program of modules `a`, `b` and `c` for the rest-reuse tests, from
/// each module's text.
fn rest_program(name: &str, a: &str, b: &str, c: &str) -> PathBuf {
    let directory = scratch(name);
    for (module, body) in [("a", a), ("b", b), ("c", c)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\nimport c\n\nfn main[log]():\n  log(f'${a.one()} ${b.two()} ${c.three()}')\n",
    )
    .unwrap();
    directory
}

/// The check under `LSC_REST_REUSE=verify`, with the cache log on: it
/// fails where a reused list differs from gathering it.
fn rest_check(directory: &Path) -> Output {
    check_with_env(directory, "on", &[], &[("LSC_REST_REUSE", "verify")])
}

/// `LSC_REST_REUSE` keeps each module's rest lists (rest_reuse.lsc): the
/// first check keeps none; after a body edit of `c` the next reads every
/// other module's and gathers `c`'s, and under `verify` the reused lists are
/// the gathered ones, node for node, or the check fails.
#[test]
fn rest_lists_are_kept_for_the_modules_an_edit_leaves() {
    let directory = rest_program(
        "rest-reuse-edit",
        "pub fn total(...xs: List<int>) -> int:\n  xs.length()\n\npub fn one() -> int:\n  total(1, 2, 3)\n",
        "import a\n\npub fn two() -> int:\n  a.total(4, 5)\n",
        "import a\n\npub fn three() -> int:\n  a.total(6)\n",
    );
    let first = rest_check(&directory);
    assert!(first.status.success(), "{}", printed(&first));
    let (kept, total) =
        rest_kept(&text(&first.stderr)).unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&first)));
    assert_eq!(kept, 0, "{}", printed(&first));
    std::fs::write(directory.join("c/c.lsc"), "import a\n\npub fn three() -> int:\n  a.total(6, 7)\n")
        .unwrap();
    let edited = rest_check(&directory);
    assert!(edited.status.success(), "{}", printed(&edited));
    let (kept, again) = rest_kept(&text(&edited.stderr))
        .unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&edited)));
    assert_eq!(again, total, "{}", printed(&edited));
    assert_eq!(kept, total - 1, "every module but c is kept: {}", printed(&edited));
}

/// A module's kept lists follow the whole program's rest parameters, which
/// its link key's G holds (rest_reuse.lsc, `restModuleKeys`): `a`
/// gives `f` a rest parameter and `c`, unchanged, calls `a.f(1, 2)`, which
/// gathers a list only now. So `c`'s lists are not reused, and under
/// `verify` the check passes. A key without the link key reuses `c`'s
/// empty lists and fails here.
#[test]
fn a_rest_parameter_in_one_module_is_not_reused_past_in_another() {
    let directory = rest_program(
        "rest-reuse-param",
        "pub fn f(x: int, y: int) -> int:\n  x.add(y, saturate)\n\npub fn one() -> int:\n  1\n",
        "pub fn two() -> int:\n  2\n",
        "import a\n\npub fn three() -> int:\n  a.f(1, 2)\n",
    );
    let first = rest_check(&directory);
    assert!(first.status.success(), "{}", printed(&first));
    std::fs::write(
        directory.join("a/a.lsc"),
        "pub fn f(x: int, ...y: List<int>) -> int:\n  x.add(y.length(), saturate)\n\npub fn one() -> int:\n  1\n",
    )
    .unwrap();
    let edited = rest_check(&directory);
    assert!(edited.status.success(), "{}", printed(&edited));
    let (kept, total) = rest_kept(&text(&edited.stderr))
        .unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&edited)));
    assert!(kept < total - 1, "c's lists must not be kept: {}", printed(&edited));
}

/// A `verify` difference is reported once (rest_reuse.lsc, `restReuseDrop`):
/// with every kept call read one node later (`LSC_TEST_CHECK_VERIFY=
/// rest-tamper`) the check fails, names the way past it, and drops the kept
/// lists, so the next check gathers them afresh and passes; the one after
/// that reuses them again. The timings record counts the reuse.
#[test]
fn a_rest_reuse_difference_fails_once_and_drops_the_kept_lists() {
    let directory = rest_program(
        "rest-reuse-drop",
        "pub fn total(...xs: List<int>) -> int:\n  xs.length()\n\npub fn one() -> int:\n  total(1, 2, 3)\n",
        "import a\n\npub fn two() -> int:\n  a.total(4, 5)\n",
        "import a\n\npub fn three() -> int:\n  a.total(6)\n",
    );
    let first = rest_check(&directory);
    assert!(first.status.success(), "{}", printed(&first));
    let tampered = check_with_env(
        &directory,
        "on",
        &[],
        &[("LSC_REST_REUSE", "verify"), ("LSC_TEST_CHECK_VERIFY", "rest-tamper")],
    );
    assert!(!tampered.status.success(), "{}", printed(&tampered));
    let said = text(&tampered.stderr);
    assert!(said.contains("LSC_REST_REUSE=verify: the reused rest lists differ"), "{said}");
    assert!(said.contains("`LSC_REST_REUSE=off` turns the reuse off"), "{said}");
    let again = rest_check(&directory);
    assert!(again.status.success(), "{}", printed(&again));
    let (kept, _) =
        rest_kept(&text(&again.stderr)).unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&again)));
    assert_eq!(kept, 0, "the kept lists were dropped: {}", printed(&again));
    let timings = directory.join("rest-timings.jsonl");
    let reused = check_with_env(
        &directory,
        "on",
        &[],
        &[("LSC_REST_REUSE", "verify"), ("LSC_TIMINGS_LOG", timings.to_str().unwrap())],
    );
    assert!(reused.status.success(), "{}", printed(&reused));
    let (kept, total) = rest_kept(&text(&reused.stderr))
        .unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&reused)));
    assert_eq!(kept, total, "{}", printed(&reused));
    let record = std::fs::read_to_string(&timings).unwrap_or_default();
    assert_eq!(cutoff_field(&record, "rest_reuse_modules"), total as u64, "{record}");
    assert_eq!(cutoff_field(&record, "rest_reuse_kept"), total as u64, "{record}");
    assert_eq!(cutoff_field(&record, "rest_reuse_verified"), total as u64, "{record}");
}

/// A struct field's default in one module and another module's kept rest
/// lists (rest_reuse.lsc): `b` builds `a.Box()`, and `a` changes
/// `Box`'s default from `pair(7, 8)` to `total(7, 8)`, a call of a function
/// with a rest parameter. The link moves a default worked out at run time
/// into a hidden function of `a` and leaves a call of it with no arguments
/// as the default (modules.lsc, `Linker.fieldDefault`), so what the spreads
/// copy into `b` is the same before and after: `b`'s lists, and the
/// defaults' digest, stay the same, `b` is reused, and under `verify` it is
/// right to be, so the check passes.
#[test]
fn a_field_default_change_keeps_the_other_modules_lists() {
    let a = |default: &str| {
        format!(
            "pub fn total(...xs: List<int>) -> int:\n  xs.length()\n\npub fn pair(x: int, y: int) -> int:\n  x.add(y, saturate)\n\npub struct Box:\n  n: int = {default}\n\npub fn one() -> int:\n  1\n"
        )
    };
    let directory = rest_program(
        "rest-reuse-default",
        &a("pair(7, 8)"),
        "import a\n\npub fn two() -> int:\n  a.Box().n\n",
        "pub fn three() -> int:\n  3\n",
    );
    let first = rest_check(&directory);
    assert!(first.status.success(), "{}", printed(&first));
    std::fs::write(directory.join("a/a.lsc"), a("total(7, 8)")).unwrap();
    let edited = rest_check(&directory);
    assert!(edited.status.success(), "{}", printed(&edited));
    let (kept, total) = rest_kept(&text(&edited.stderr))
        .unwrap_or_else(|| panic!("no rest reuse line: {}", printed(&edited)));
    assert_eq!(kept, total - 1, "every module but a is kept: {}", printed(&edited));
}

#[test]
fn lsc_check_timings_prints_each_phase() {
    let directory = scratch("check-timings");
    program(&directory);
    let has = |err: &str, phase: &str| {
        let prefix = format!("lsc timing: {phase} ");
        err.lines().any(|line| {
            line.strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(" ms"))
                .is_some_and(|ms| !ms.is_empty() && ms.chars().all(|c| c.is_ascii_digit()))
        })
    };
    let first = check_with(&directory, "plain", &["--timings"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = check_with(&directory, "plain", &["--timings"]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    let err = text(&second.stderr);
    for phase in
        ["load", "link read", "link", "link store", "check start", "check loop", "check end", "typecheck"]
    {
        assert!(has(&err, phase), "no {phase} line: {err}");
    }
    // The start's parts, as `checkStartAs` marks them (check_reuse_reasons.lsc, `checkMarkTimes`),
    // and the contents' and the end's: each part's line, in its order, and
    // each list summing to its phase's line.
    let line_of = |phase: &str| -> (usize, u64) {
        let prefix = format!("lsc timing: {phase} ");
        err.lines()
            .enumerate()
            .find_map(|(at, line)| {
                let ms = line.strip_prefix(prefix.as_str())?.strip_suffix(" ms")?;
                Some((at, ms.parse().ok()?))
            })
            .unwrap_or_else(|| panic!("no {phase} line: {err}"))
    };
    for (phase, names) in [
        ("check start", &CHECK_START_PARTS[..]),
        ("check contents", &CHECK_CONTENTS_PARTS[..]),
        ("check end", &CHECK_END_PARTS[..]),
    ] {
        let parts: Vec<(usize, u64)> = names.iter().map(|name| line_of(&format!("{phase} {name}"))).collect();
        let sum: u64 = parts.iter().map(|(_, ms)| ms).sum();
        assert_eq!(sum, line_of(phase).1, "the {phase} parts do not sum to {phase}: {err}");
        assert!(parts.windows(2).all(|w| w[0].0 < w[1].0), "the {phase} parts out of order: {err}");
    }
    assert!(err.lines().any(|line| line.starts_with("lsc timing: link kept ")), "{err}");
    assert!(err.lines().any(|line| line.starts_with("lsc timing: check kept ")), "{err}");
    let plain = check_with(&directory, "plain", &[]);
    assert!(!text(&plain.stderr).contains("lsc timing:"), "{}", text(&plain.stderr));
    let twice = check_with(&directory, "plain", &["--timings", "--timings"]);
    assert!(!twice.status.success());
    assert!(text(&twice.stderr).contains("`--timings` is given twice"), "{}", text(&twice.stderr));
    let each = check_with(&directory, "plain", &["--timings", "--each"]);
    assert!(!each.status.success());
    assert!(
        text(&each.stderr).contains("`--timings` times one program's check: drop `--each`"),
        "{}",
        text(&each.stderr)
    );

    // A folder: `checkedLoaded`, with `withheld` last.
    let folder = scratch("check-timings-folder");
    program(&folder);
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    command
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache-folder"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_LINK_CACHE")
        .args(["check", "--timings", "."]);
    let folder_checked = output_of(&mut command);
    assert!(folder_checked.status.success(), "{}", text(&folder_checked.stderr));
    let err = text(&folder_checked.stderr);
    for phase in ["load", "link", "typecheck", "withheld"] {
        assert!(has(&err, phase), "no {phase} line for a folder: {err}");
    }

    // A file with no imports, passing and failing: `load` and `typecheck`.
    let alone = scratch("check-timings-alone");
    std::fs::write(alone.join("main.lsc"), "fn main[log]():\n  log(\"alone\")\n").unwrap();
    let passed = check_with(&alone, "plain", &["--timings"]);
    assert!(passed.status.success(), "{}", text(&passed.stderr));
    for phase in ["load", "typecheck"] {
        assert!(has(&text(&passed.stderr), phase), "no {phase} line alone: {}", text(&passed.stderr));
    }
    std::fs::write(alone.join("main.lsc"), "fn main[log]():\n  log(1 + \"x\")\n").unwrap();
    let failed = check_with(&alone, "plain", &["--timings"]);
    assert!(!failed.status.success(), "{}", text(&failed.stderr));
    assert!(
        has(&text(&failed.stderr), "typecheck"),
        "no typecheck line on a failed check: {}",
        text(&failed.stderr)
    );
    // A program of modules that fails prints its `typecheck` line too.
    edit(&directory, "b/b.lsc", "\"hello\"", "1 + \"hello\"");
    let failed_modules = check_with(&directory, "plain", &["--timings"]);
    assert!(!failed_modules.status.success(), "{}", text(&failed_modules.stderr));
    assert!(
        has(&text(&failed_modules.stderr), "typecheck"),
        "no typecheck line on a failed check of modules: {}",
        text(&failed_modules.stderr)
    );
}

/// `lsc check` loads as `lsc build` does (check_source.lsc,
/// `checkTreesFilled`): from the second check on, the loader takes from the
/// import memo the imports of each module whose text it knows, and parses
/// only the root and a module edited since; the
/// first stores the modules' trees (`LSC_TREE_STORE`), the second and third
/// read them from the tree cache, and an edit in `b` parses `b` alone. Each
/// check prints what a check without the cache prints, and
/// `LSC_SOURCES_CACHE=verify` compares each tree read with its parse.
#[test]
fn a_warm_check_reads_its_modules_trees_from_the_cache() {
    let directory = scratch("check-trees-kept");
    program(&directory);
    let logged = |output: &Output, prefix: &str| -> String {
        let err = text(&output.stderr);
        err.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("no {prefix:?} line: {err}"))
            .to_string()
    };
    let cold = check_with(&directory, "on", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    // The first check parsed every module and stored each tree
    // (`LSC_TREE_STORE`). The second takes the imports from the memo it
    // wrote and reads the trees it stored; the third reads them again.
    let second = check_with(&directory, "on", &[]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert_eq!(logged(&second, "lsc check: loader parsed "), "0 of 2 modules, the root aside");
    assert_eq!(logged(&second, "lsc check: tree cache: "), "2 read, 0 parsed");
    let warm = check_with(&directory, "on", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert_eq!(logged(&warm, "lsc check: loader parsed "), "0 of 2 modules, the root aside");
    assert_eq!(logged(&warm, "lsc check: tree cache: "), "2 read, 0 parsed");
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&warm), check_printed(&off));
    edit(&directory, "b/b.lsc", "\"hello\"", "\"hullo\"");
    let edited = check_with(&directory, "on", &[]);
    assert!(edited.status.success(), "{}", text(&edited.stderr));
    assert_eq!(logged(&edited, "lsc check: loader parsed "), "1 of 2 modules, the root aside");
    assert_eq!(logged(&edited, "lsc check: tree cache: "), "1 read, 0 parsed");
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&edited), check_printed(&off));
    // `b`'s new text was parsed by the loader, and the check before stored
    // its tree: the next check takes its imports from the memo and reads
    // both trees, and compares them with their parses.
    let verified = check_with_env(&directory, "on", &[], &[("LSC_SOURCES_CACHE", "verify")]);
    assert!(verified.status.success(), "{}", text(&verified.stderr));
    assert_eq!(logged(&verified, "lsc check: tree cache: "), "2 read, 0 parsed");
    assert_eq!(logged(&verified, "lsc check: tree cache verify: "), "2 compared");
    // A broken edit in `b` gives the error a check without the cache gives.
    edit(&directory, "b/b.lsc", "\"hullo\"", "1 + \"hullo\"");
    let broken = check_with(&directory, "on", &[]);
    assert!(!broken.status.success(), "{}", text(&broken.stderr));
    let off = check_with(&directory, "off", &[]);
    assert_eq!(check_printed(&broken), check_printed(&off));
}

/// A memo the loader didn't write is passed over by `lsc check` as by
/// `lsc build` (compiler_lsc_build_cache.rs's memo test;
/// check_source.lsc, `checkLoadAgain`): a damaged memo, a line cut short
/// right after its key, a whole, sealed line that names other imports than
/// its module's text, and one that names a module there is none of, each
/// give what a check with the build cache off gives; the last two make the
/// check load again without the memo and say so (the forged line through
/// `memoHeld`, the missing module through the failed load), and each time
/// the memo is written again, so the next check takes every module's
/// imports from it.
#[test]
fn a_check_passes_over_a_memo_it_did_not_write() {
    let directory = scratch("check-memo-forged");
    program(&directory);
    let logged = |output: &Output, prefix: &str| -> String {
        let err = text(&output.stderr);
        err.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("no {prefix:?} line: {err}"))
            .to_string()
    };
    let first = check_with(&directory, "on", &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let off = check_with(&directory, "off", &[]);
    let memo = directory.join("cache-on/lsc/build/imports-memo-2");
    assert!(memo.exists(), "no memo");
    let kept = std::fs::read_to_string(&memo).unwrap();
    let parsed_all = "2 of 2 modules, the root aside";
    let parsed_none = "0 of 2 modules, the root aside";
    // A damaged memo: every module parses, and the memo is written again.
    // Each memo written here is sealed again (cache.lsc, `cacheRecordText`),
    // so its lines' own checks are what pass it over.
    std::fs::write(&memo, "not a memo\n\t\nzz\t1,2,a\n").unwrap();
    cache_seal::reseal_record(&memo);
    let damaged = check_with(&directory, "on", &[]);
    assert!(damaged.status.success(), "{}", text(&damaged.stderr));
    assert_eq!(logged(&damaged, "lsc check: loader parsed "), parsed_all);
    assert_eq!(check_printed(&damaged), check_printed(&off));
    let again = check_with(&directory, "on", &[]);
    assert_eq!(logged(&again, "lsc check: loader parsed "), parsed_none, "the memo written again");
    // A line cut short right after its key: b's line, which names a.
    let b_line = kept
        .lines()
        .find(|line| line.split('\t').nth(1).is_some_and(|i| i.ends_with(",a")))
        .unwrap_or_else(|| panic!("no line naming a: {kept}"));
    let key = b_line.split('\t').next().unwrap();
    std::fs::write(&memo, format!("{key}\t")).unwrap();
    cache_seal::reseal_record(&memo);
    let cut = check_with(&directory, "on", &[]);
    assert!(cut.status.success(), "{}", text(&cut.stderr));
    assert_eq!(logged(&cut, "lsc check: loader parsed "), parsed_all);
    assert_eq!(check_printed(&cut), check_printed(&off));
    let again = check_with(&directory, "on", &[]);
    assert_eq!(
        logged(&again, "lsc check: loader parsed "),
        parsed_none,
        "the memo written again after the cut line"
    );
    // A whole, sealed line naming no imports for b, which imports a: the
    // load leaves a out, b's tree names a, and the check loads again
    // without the memo, giving the same output.
    let body = format!("{key}\t");
    let forged = format!("{body}\t{}\n", sha256::hex(&sha256::digest(body.as_bytes())));
    std::fs::write(&memo, &forged).unwrap();
    cache_seal::reseal_record(&memo);
    let forged_check = check_with(&directory, "on", &[]);
    assert!(forged_check.status.success(), "{}", text(&forged_check.stderr));
    assert!(
        text(&forged_check.stderr)
            .contains("lsc check: the load with the import memo failed: checking again without it"),
        "{}",
        text(&forged_check.stderr)
    );
    assert_eq!(check_printed(&forged_check), check_printed(&off));
    let repaired = check_with(&directory, "on", &[]);
    assert_eq!(
        logged(&repaired, "lsc check: loader parsed "),
        parsed_none,
        "the memo written again over the forged line"
    );
    // A sealed line for b that names a module there is none of: the load
    // with the memo fails, and the check loads again without it, says so,
    // passes as without the cache, and writes the memo again.
    let body = format!("{key}\t1,1,zz");
    let missing = format!("{body}\t{}\n", sha256::hex(&sha256::digest(body.as_bytes())));
    std::fs::write(&memo, &missing).unwrap();
    cache_seal::reseal_record(&memo);
    let failed_load = check_with(&directory, "on", &[]);
    assert!(failed_load.status.success(), "{}", text(&failed_load.stderr));
    assert!(
        text(&failed_load.stderr)
            .contains("lsc check: the load with the import memo failed: checking again without it"),
        "{}",
        text(&failed_load.stderr)
    );
    assert_eq!(check_printed(&failed_load), check_printed(&off));
    let after = check_with(&directory, "on", &[]);
    assert_eq!(
        logged(&after, "lsc check: loader parsed "),
        parsed_none,
        "the memo written again over the line naming no module"
    );
}

/// The check cache's cutoff file (compiler/lsc/check_cache.lsc,
/// `checkCutoffTrip`) anywhere under `cache`, if a check wrote one.
fn cutoff_trip_in(cache: &Path) -> Option<PathBuf> {
    let mut stack = vec![cache.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|name| name == "check-cutoff-off") {
                return Some(path);
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                stack.push(path);
            }
        }
    }
    None
}

/// The environment of a check-cutoff test's command: its cache, the cutoff
/// under `verify` (every kept run compared), CI on or off (fix_on_build.lsc,
/// `fixInCi`, our runners included), `hook` as `LSC_TEST_CHECK_VERIFY`
/// where not "", and a timings record at `timings` where not empty.
fn cutoff_command(directory: &Path, cache: &Path, hook: &str, ci: bool, timings: Option<&Path>) -> Command {
    let mut command = lsc_command();
    // Relocation on, as these tests check it, whatever lsc's default.
    command.env("LSC_CHECK_RELOCATE", "on");
    // Pin one module-keys mode across ci=false warm and ci=true check on the
    // same cache directory (unset defaults to `on` off CI and `verify` in CI,
    // which use different key families).
    command.env("LSC_MODULE_KEYS", "on");
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_CHECK_CUTOFF", "verify")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS)
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_TEST_CHECK_CUTOFF_MS")
        .env_remove("LSC_TEST_CHECK_FRESH_MS")
        .env_remove("LSC_TIMINGS_LOG")
        .env_remove("JENKINS_URL")
        .env_remove("TF_BUILD")
        .env_remove("TEAMCITY_VERSION")
        .env_remove("MAC_CI_SANDBOX")
        .env_remove("PICK_HOST")
        .env_remove("LSC_RESERVED_HOST")
        .env_remove("LSC_STRICT_RUNNER");
    if ci {
        command.env("CI", "true");
    } else {
        command.env_remove("CI");
        if matches!(std::env::var("USER").as_deref(), Ok("pr-run") | Ok("pr-gate")) {
            command.env("USER", "tester");
        }
    }
    if !hook.is_empty() {
        command.env("LSC_TEST_CHECK_VERIFY", hook);
    }
    // A run given no log of its own writes none: its forced mismatches
    // must not reach the host's log, which the fleet's nightly sums
    // (.cargo/config.toml's `LSC_TIMINGS_LOG = "off"`, removed above).
    command.env("LSC_TIMINGS_LOG", timings.map_or(std::ffi::OsStr::new("off"), Path::as_os_str));
    command
}

/// The whole number after `"<name>":` in a timings record, or 0.
fn cutoff_field(record: &str, name: &str) -> u64 {
    let mark = format!("\"{name}\":");
    record
        .split_once(&mark)
        .map(|(_, rest)| rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// The check cache's cutoff:
/// under `LSC_CHECK_CUTOFF=verify`, every kept run is checked again and
/// compared, and its timings record counts them (`check_cutoff_compared`).
/// A kept run that differs (forced by `LSC_TEST_CHECK_VERIFY=cutoff:b`)
/// prints `CHECK-CUTOFF-MISMATCH` and writes the cache's
/// `check-cutoff-off` file; in CI the check fails with lsc's own error, no
/// place in the program; elsewhere it goes on under lsc2's own identity,
/// passes and counts `check_cutoff_mismatch`. With the file there, the
/// next check keys by lsc's own identity and compares nothing.
#[test]
fn a_check_cutoff_mismatch_trips_the_lane_and_fails_in_ci() {
    let directory = scratch("check-cutoff");
    program(&directory);
    let cache = directory.join("cache");
    let run = |hook: &str, ci: bool, timings: Option<&Path>| -> Output {
        let mut command = cutoff_command(&directory, &cache, hook, ci, timings);
        command.args(["check", "main.lsc"]);
        output_of(&mut command)
    };
    let warm = run("", false, None);
    assert!(warm.status.success(), "the first check failed:\n{}", printed(&warm));
    let clean_timings = directory.join("clean-timings.jsonl");
    let clean = run("", true, Some(&clean_timings));
    assert!(clean.status.success(), "a check comparing every kept run failed:\n{}", printed(&clean));
    assert!(!text(&clean.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&clean));
    assert!(cutoff_trip_in(&cache).is_none(), "a clean check wrote the cutoff's file");
    let record = std::fs::read_to_string(&clean_timings).unwrap();
    assert!(cutoff_field(&record, "check_cutoff_compared") > 0, "the clean check's record: {record}");
    assert!(!record.contains("check_cutoff_mismatch"), "the clean check's record: {record}");
    let strict = run("cutoff:b", true, None);
    let strict_err = text(&strict.stderr);
    assert!(!strict.status.success(), "a mismatch in CI passed:\n{}", printed(&strict));
    assert!(strict_err.contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&strict));
    // lsc's own failure, not an error at a place in the program.
    assert!(
        strict_err
            .lines()
            .any(|line| line.starts_with("error: LSC_CHECK_CUTOFF: the kept check of b differs")),
        "{}",
        printed(&strict)
    );
    assert!(!strict_err.contains("main.lsc:1:1"), "{}", printed(&strict));
    let trip = cutoff_trip_in(&cache).unwrap_or_else(|| panic!("no check-cutoff-off:\n{}", printed(&strict)));
    std::fs::remove_file(&trip).unwrap();
    let loose_timings = directory.join("loose-timings.jsonl");
    let loose = run("cutoff:b", false, Some(&loose_timings));
    assert!(loose.status.success(), "a mismatch off CI failed:\n{}", printed(&loose));
    assert!(text(&loose.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&loose));
    assert!(cutoff_trip_in(&cache).is_some(), "no check-cutoff-off off CI:\n{}", printed(&loose));
    let record = std::fs::read_to_string(&loose_timings).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_mismatch"), 1, "the mismatch's record: {record}");
    let tripped = run("cutoff:b", true, None);
    assert!(tripped.status.success(), "a check under the lane's file failed:\n{}", printed(&tripped));
    assert!(!text(&tripped.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&tripped));
}

/// A forced mismatch run with no timings path of its own (`cutoff_command`
/// given `None`) writes no timings record to the host's log, which the
/// fleet's nightly counts: with its home and state in the test's folder,
/// neither its warm run nor its forced mismatch writes a timings log
/// (`timings.jsonl` or a rotated one) there.
#[test]
fn a_forced_check_cutoff_mismatch_logs_no_timings_of_the_host() {
    let directory = scratch("check-cutoff-no-host-log");
    program(&directory);
    let cache = directory.join("cache");
    let home = directory.join("home");
    let state = directory.join("state");
    let run = |hook: &str| -> Output {
        let mut command = cutoff_command(&directory, &cache, hook, true, None);
        command.env("HOME", &home).env("XDG_STATE_HOME", &state).args(["check", "main.lsc"]);
        output_of(&mut command)
    };
    let warm = run("");
    assert!(warm.status.success(), "the first check failed:\n{}", printed(&warm));
    let strict = run("cutoff:b");
    assert!(!strict.status.success(), "a mismatch in CI passed:\n{}", printed(&strict));
    assert!(text(&strict.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&strict));
    let logged = timings_logs_under(&[&home, &state]);
    assert!(logged.is_empty(), "a run given no timings path logged to the host's timings: {logged:?}");
}

/// The check cutoff's budget under `on` (check_cache.lsc,
/// `checkCutoffTake`): two modules of 40 functions each, both drawn by the
/// test hook `LSC_TEST_CHECK_DRAW=a|b`. The budget is 64 functions
/// (a 50th of the check's, at least 64), so the first kept run is checked
/// again and the second is skipped, counted and logged. With `a` edited, its
/// run misses and is checked anyway, which spends none of the budget, so
/// `b`, kept, fits and is compared.
#[test]
fn the_check_cutoff_checks_drawn_runs_within_its_budget_and_a_miss_spends_none() {
    let directory = scratch("check-cutoff-budget");
    for module in ["a", "b"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("pub fn {module}{i}() -> int:\n  {i}\n\n"));
        }
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\n\nfn main[log]():\n  log(f'${a.a1()} ${b.b2()}')\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let run = |draw: &str, timings: Option<&Path>| -> Output {
        let mut command = cutoff_command(&directory, &cache, "", false, timings);
        command.env("LSC_CHECK_CUTOFF", "on").args(["check", "main.lsc"]);
        if !draw.is_empty() {
            command.env("LSC_TEST_CHECK_DRAW", draw);
        }
        output_of(&mut command)
    };
    let cold = run("", None);
    assert!(cold.status.success(), "the first check failed:\n{}", printed(&cold));
    let both = directory.join("both.jsonl");
    let drawn = run("a|b", Some(&both));
    assert!(drawn.status.success(), "{}", printed(&drawn));
    let record = std::fs::read_to_string(&both).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_compared"), 1, "{record}\n{}", printed(&drawn));
    assert_eq!(cutoff_field(&record, "check_cutoff_skipped"), 1, "{record}\n{}", printed(&drawn));
    assert!(
        text(&drawn.stderr).contains("check cutoff skipped b: past its budget of 64 functions"),
        "{}",
        printed(&drawn)
    );
    // `a` edited: its run misses, and spends nothing; `b` fits.
    edit(&directory, "a/a.lsc", "pub fn a0() -> int:\n  0\n", "pub fn a0() -> int:\n  1\n");
    let missed = directory.join("missed.jsonl");
    let after = run("a|b", Some(&missed));
    assert!(after.status.success(), "{}", printed(&after));
    let record = std::fs::read_to_string(&missed).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_compared"), 1, "{record}\n{}", printed(&after));
    assert_eq!(cutoff_field(&record, "check_cutoff_skipped"), 0, "{record}\n{}", printed(&after));
}

/// The check cutoff's sample by default (check_cache.lsc,
/// `checkCutoffSampleFor`, `checkCutoffTake`): with `LSC_CHECK_CUTOFF`
/// unset, an edit build (no CI, not our runners) keys by the checker's
/// digest but checks no drawn kept run again, while a build in CI does
/// (the same kept run `a`, drawn by `LSC_TEST_CHECK_DRAW`, compared once);
/// `keys` never samples, `on` forces it; and under `on`, a time cap of 0 ms
/// (`LSC_TEST_CHECK_CUTOFF_MS`) skips every drawn run, counted as capped.
#[test]
fn the_check_cutoff_samples_by_default_in_ci_alone_and_within_its_time_cap() {
    let directory = scratch("check-cutoff-default");
    for module in ["a", "b"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("pub fn {module}{i}() -> int:\n  {i}\n\n"));
        }
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\n\nfn main[log]():\n  log(f'${a.a1()} ${b.b2()}')\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let run = |mode: &str, ci: bool, cap: &str, timings: &Path| -> (Output, String) {
        let mut command = cutoff_command(&directory, &cache, "", ci, Some(timings));
        if mode.is_empty() {
            command.env_remove("LSC_CHECK_CUTOFF");
        } else {
            command.env("LSC_CHECK_CUTOFF", mode);
        }
        command.env("LSC_TEST_CHECK_DRAW", "a").args(["check", "main.lsc"]);
        if !cap.is_empty() {
            command.env("LSC_TEST_CHECK_CUTOFF_MS", cap);
        }
        let output = output_of(&mut command);
        let record = std::fs::read_to_string(timings).unwrap_or_default();
        (output, record)
    };
    let (cold, _) = run("", false, "", &directory.join("cold.jsonl"));
    assert!(cold.status.success(), "{}", printed(&cold));
    for (name, mode, ci, cap, compared, capped) in [
        ("an edit build", "", false, "", 0, 0),
        ("CI", "", true, "", 1, 0),
        ("keys in CI", "keys", true, "", 0, 0),
        ("on, an edit build", "on", false, "", 1, 0),
        ("on, a cap of 0 ms", "on", false, "0", 0, 1),
    ] {
        let (output, record) =
            run(mode, ci, cap, &directory.join(format!("{}.jsonl", name.replace([' ', ','], "-"))));
        assert!(output.status.success(), "{name}: {}", printed(&output));
        assert_eq!(
            cutoff_field(&record, "check_cutoff_compared"),
            compared,
            "{name}: {record}\n{}",
            printed(&output)
        );
        assert_eq!(
            cutoff_field(&record, "check_cutoff_capped"),
            capped,
            "{name}: {record}\n{}",
            printed(&output)
        );
        assert_eq!(
            cutoff_field(&record, "check_cutoff_skipped"),
            0,
            "{name}: {record}\n{}",
            printed(&output)
        );
    }
}

/// A drawn kept run the cutoff does not take keeps the deferred barrier
/// (check_cache.lsc, `checkLinkedKept`'s `defer`): under `on` with a time
/// cap of 0 ms, run `b`, drawn after `a`'s hit deferred its tables, is
/// skipped as capped and replays as a plain hit, so the loop applies no
/// deferred table before it (`check_loop_barriers` 0, as under `keys`).
/// Taken, the same draw applies `a`'s tables first to compare `b`
/// (`check_loop_barriers` 1). Before, every drawn run did, and a check of
/// a large program whose draws mostly passed the cap replayed nearly every table
/// serially (a bench host, Nov 27).
#[test]
fn a_drawn_run_past_the_cap_defers_as_a_plain_hit() {
    let directory = scratch("check-cutoff-defer");
    for module in ["a", "b"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("pub fn {module}{i}() -> int:\n  {i}\n\n"));
        }
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\n\nfn main[log]():\n  log(f'${a.a1()} ${b.b2()}')\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let run = |mode: &str, cap: &str, timings: &Path| -> (Output, String) {
        let mut command = cutoff_command(&directory, &cache, "", false, Some(timings));
        command.env("LSC_CHECK_CUTOFF", mode).env("LSC_TEST_CHECK_DRAW", "b").args(["check", "main.lsc"]);
        if !cap.is_empty() {
            command.env("LSC_TEST_CHECK_CUTOFF_MS", cap);
        }
        let output = output_of(&mut command);
        let record = std::fs::read_to_string(timings).unwrap_or_default();
        (output, record)
    };
    let (cold, _) = run("keys", "", &directory.join("cold.jsonl"));
    assert!(cold.status.success(), "{}", printed(&cold));
    for (name, mode, cap, compared, capped, barriers) in [
        ("keys", "keys", "", 0, 0, 0),
        ("on, a cap of 0 ms", "on", "0", 0, 1, 0),
        ("on, taken", "on", "", 1, 0, 1),
    ] {
        let (output, record) =
            run(mode, cap, &directory.join(format!("{}.jsonl", name.replace([' ', ','], "-"))));
        assert!(output.status.success(), "{name}: {}", printed(&output));
        // A record was written for this check, so a field left out means 0,
        // and both kept runs were read back, so the check was all hits.
        assert!(record.contains("\"exit\":0"), "{name}: no record: {record}\n{}", printed(&output));
        let said = text(&output.stderr);
        for module in ["a", "b"] {
            assert!(
                said.lines().any(|line| line == format!("lsc check: check hit {module}")),
                "{name}: {module} not read back\n{}",
                printed(&output)
            );
        }
        assert_eq!(
            cutoff_field(&record, "check_cutoff_compared"),
            compared,
            "{name}: {record}\n{}",
            printed(&output)
        );
        assert_eq!(
            cutoff_field(&record, "check_cutoff_capped"),
            capped,
            "{name}: {record}\n{}",
            printed(&output)
        );
        assert_eq!(
            cutoff_field(&record, "check_loop_barriers"),
            barriers,
            "{name}: {record}\n{}",
            printed(&output)
        );
    }
}

/// The check cutoff's time cap (check_cache.lsc, `checkCutoffLimit`):
/// two modules of 20 functions each, both drawn, fit the budget of 64
/// functions; with each fresh check counted as 300 ms
/// (`LSC_TEST_CHECK_FRESH_MS`), the first spends the 250 ms cap, so the
/// second is skipped as capped (`check_cutoff_capped`), not as past the
/// budget (`check_cutoff_skipped`), and the log says which.
#[test]
fn the_check_cutoffs_time_cap_skips_a_later_draw_apart_from_its_budget() {
    let directory = scratch("check-cutoff-capped");
    for module in ["a", "b"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("pub fn {module}{i}() -> int:\n  {i}\n\n"));
        }
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\n\nfn main[log]():\n  log(f'${a.a1()} ${b.b2()}')\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let run = |fresh: &str, timings: Option<&Path>| -> Output {
        let mut command = cutoff_command(&directory, &cache, "", false, timings);
        command.env("LSC_CHECK_CUTOFF", "on").env("LSC_TEST_CHECK_DRAW", "a|b").args(["check", "main.lsc"]);
        if !fresh.is_empty() {
            command.env("LSC_TEST_CHECK_FRESH_MS", fresh);
        }
        output_of(&mut command)
    };
    let cold = run("", None);
    assert!(cold.status.success(), "{}", printed(&cold));
    let both = directory.join("both.jsonl");
    let within = run("", Some(&both));
    assert!(within.status.success(), "{}", printed(&within));
    let record = std::fs::read_to_string(&both).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_compared"), 2, "{record}\n{}", printed(&within));
    let capped_path = directory.join("capped.jsonl");
    let capped = run("300", Some(&capped_path));
    assert!(capped.status.success(), "{}", printed(&capped));
    let record = std::fs::read_to_string(&capped_path).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_compared"), 1, "{record}\n{}", printed(&capped));
    assert_eq!(cutoff_field(&record, "check_cutoff_capped"), 1, "{record}\n{}", printed(&capped));
    assert_eq!(cutoff_field(&record, "check_cutoff_skipped"), 0, "{record}\n{}", printed(&capped));
    assert!(text(&capped.stderr).contains(": past its cap of 250 ms"), "{}", printed(&capped));
}

/// The check cutoff spends its budget only where it compares: a drawn
/// run whose kept job is refused (`LSC_TEST_CHECK_VERIFY=refuse:b`) is
/// checked again serially and compared with nothing, so it spends none of
/// the budget, and `c`, drawn after it, still fits. `b` and `c` hold 40
/// functions each, so the budget of 64 holds one of them. A closure added
/// in `a` moves its cross digest, so `b`'s and `c`'s chained keys miss and
/// their kept jobs are read.
#[test]
fn a_refused_kept_job_spends_none_of_the_cutoffs_budget() {
    let directory = scratch("cutoff-refused-job");
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  2\n")
        .unwrap();
    for module in ["b", "c"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("pub fn {module}{i}() -> int:\n  {i}\n\n"));
        }
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
    std::fs::write(
        directory.join("main.lsc"),
        "import a\nimport b\nimport c\n\nfn main[log]():\n  log(a.f().add(b.b1(), saturate).add(c.c2(), saturate))\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let run = |verify: &str, draw: &str, timings: Option<&Path>| -> Output {
        let mut command = cutoff_command(&directory, &cache, verify, false, timings);
        command.env("LSC_CHECK_CUTOFF", "on").env("LSC_CHECK_JOBS", "4").args(["check", "main.lsc"]);
        if !draw.is_empty() {
            command.env("LSC_TEST_CHECK_DRAW", draw);
        }
        output_of(&mut command)
    };
    let cold = run("", "", None);
    assert!(cold.status.success(), "{}", printed(&cold));
    edit(
        &directory,
        "a/a.lsc",
        "pub fn s() -> int:\n  2\n",
        "pub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n",
    );
    let record = directory.join("refused.jsonl");
    let refused = run("refuse:b", "b|c", Some(&record));
    assert!(refused.status.success(), "{}", printed(&refused));
    let log = text(&refused.stderr);
    assert!(log.contains("lsc check: check hit c: its kept job merged"), "c's kept job did not merge: {log}");
    let record = std::fs::read_to_string(&record).unwrap();
    assert_eq!(cutoff_field(&record, "check_cutoff_compared"), 1, "{record}\n{log}");
    assert_eq!(cutoff_field(&record, "check_cutoff_skipped"), 0, "{record}\n{log}");
}

/// The check cutoff's compare of a kept job that merged (check_cache.lsc,
/// "its merged job differs"): with jobs, an edit above a closure in
/// `early` moves D's chain, so `late`'s chained key misses and its kept
/// job merges (as `a_statement_above_a_closure_keeps_the_later_modules`
/// shows). Under `LSC_CHECK_CUTOFF=verify`, a clean build compares the
/// merged job and passes; a forced mismatch at it fails a build in CI with
/// lsc's own error and writes the lane's file.
#[test]
fn a_check_cutoff_mismatch_at_a_merged_kept_job_fails_in_ci() {
    let directory = scratch("check-cutoff-job");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), EARLY_CLOSURES).unwrap();
    std::fs::write(directory.join("late/late.lsc"), LATE_CLOSURES).unwrap();
    std::fs::write(directory.join("main.lsc"), MAIN_CLOSURES).unwrap();
    std::fs::create_dir_all(directory.join("out")).unwrap();
    let cache = directory.join("cache");
    let build_to = |hook: &str, ci: bool, timings: Option<&Path>| -> Output {
        let mut command = cutoff_command(&directory, &cache, hook, ci, timings);
        command.env("LSC_CHECK_JOBS", "4").args(["build", "main.lsc", "-o", "out/out"]);
        output_of(&mut command)
    };
    let build = |hook: &str, ci: bool| -> Output { build_to(hook, ci, None) };
    let cold = build("", false);
    assert!(cold.status.success(), "the cold build failed:\n{}", printed(&cold));
    edit(
        &directory,
        "early/early.lsc",
        "  xs.map(s => \"PR: \" + s)\n",
        "  prefix = \"PR\"\n  xs.map(s => prefix + \": \" + s)\n",
    );
    let strict = build("cutoff:late", true);
    let err = text(&strict.stderr);
    assert!(
        err.contains("check hit late: its kept job merged"),
        "late's kept job did not merge:\n{}",
        printed(&strict)
    );
    assert!(!strict.status.success(), "a merged job's mismatch in CI passed:\n{}", printed(&strict));
    assert!(err.contains("its merged job differs"), "{}", printed(&strict));
    assert!(
        err.lines().any(|line| line.starts_with("error: LSC_CHECK_CUTOFF: the kept check of late differs")),
        "{}",
        printed(&strict)
    );
    assert!(cutoff_trip_in(&cache).is_some(), "no check-cutoff-off:\n{}", printed(&strict));
    // Without the hook, the next edit's merge compares equal and the build passes
    // (the lane's file removed, so the cutoff is on again).
    std::fs::remove_file(cutoff_trip_in(&cache).unwrap()).unwrap();
    edit(
        &directory,
        "early/early.lsc",
        "  xs.each(): _ => pass\n",
        "  if xs.length() > 9: pass\n  xs.each(): _ => pass\n",
    );
    let clean_timings = directory.join("clean-timings.jsonl");
    let clean = build_to("", true, Some(&clean_timings));
    assert!(clean.status.success(), "a clean build under verify failed:\n{}", printed(&clean));
    assert!(
        text(&clean.stderr).contains("check hit late: its kept job merged"),
        "late's kept job did not merge in the clean build:\n{}",
        printed(&clean)
    );
    assert!(!text(&clean.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&clean));
    let record = std::fs::read_to_string(&clean_timings).unwrap();
    assert!(cutoff_field(&record, "check_cutoff_compared") > 0, "the clean build's record: {record}");
    assert_eq!(cutoff_field(&record, "check_cutoff_mismatch"), 0, "the clean build's record: {record}");
}

/// The Nov 26 incident's shape under the check cutoff's
/// keys: the two programs of
/// `a_kept_check_read_in_a_program_whose_earlier_sections_differ_moves_its_ids_by_section`,
/// over one cache, with relocation on, `LSC_CHECK_CUTOFF=verify` and
/// `LSC_CHECK_JOBS=4`. Before ids past the slots moved by their own section, the second build read
/// m's kept check with ids relocation had moved by the wrong amount, and the cutoff found
/// it differ (`CHECK-CUTOFF-MISMATCH`, "its delta differs"; the trip files of
/// Nov 26 on two build hosts). Keyed by the cutoff's identity in place
/// of lsc's own, m's read must still be refused (a miss), and nothing the
/// cutoff compares may differ.
#[test]
fn the_incidents_two_programs_under_the_check_cutoff_miss_m_and_trip_nothing() {
    let directory = scratch("check-cutoff-across");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn listed(...xs: List<int>) -> int:\n  xs.length()\n\npub fn f() -> int:\n  listed(1, 2, 3)\n\npub fn s() -> int:\n  3\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("seam.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(m.listed(4, 5), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("deployer.lsc"),
        "import m\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(2, saturate))\n",
    )
    .unwrap();
    std::fs::create_dir_all(directory.join("out")).unwrap();
    let cache = directory.join("cache");
    let timings = directory.join("timings.jsonl");
    let build = |source: &str| -> Output {
        let mut command = cutoff_command(&directory, &cache, "", false, Some(&timings));
        command.env("LSC_CHECK_JOBS", "4").args(["build", source, "-o", "out/out"]);
        output_of(&mut command)
    };
    let first = build("seam.lsc");
    assert!(first.status.success(), "the first program's build failed:\n{}", printed(&first));
    let second = build("deployer.lsc");
    let err = text(&second.stderr);
    assert!(second.status.success(), "the second program's build failed:\n{}", printed(&second));
    assert!(!err.contains("CHECK-CUTOFF-MISMATCH"), "the cutoff found a kept run differ:\n{err}");
    assert!(cutoff_trip_in(&cache).is_none(), "the second build wrote the cutoff's file:\n{err}");
    // As in the test without the cutoff: m hits, its ids past the slots
    // keyed and moved by their section (`csPutNode`'s tag 4).
    assert!(err.lines().any(|line| line == "lsc build: check hit m"), "m did not hit:\n{err}");
    let record = std::fs::read_to_string(&timings).unwrap();
    // Under `LSC_CHECK_CUTOFF=verify`, the cutoff checks m's relocated
    // kept check again and compares it, and it does not differ.
    assert!(
        record.lines().any(|line| cutoff_field(line, "check_cutoff_compared") > 0),
        "no build compared a kept run: {record}"
    );
    assert!(
        record.lines().all(|line| !line.contains("check_cutoff_mismatch")
            || cutoff_field(line, "check_cutoff_mismatch") == 0),
        "a build counted a mismatch: {record}"
    );
}

/// A module grown past its slot moves b's base, so b's kept
/// check is a hit with moves (relocation, which `cutoff_command` sets on). Under the
/// cutoff's `verify` every kept run is compared, so the sample's compare of
/// a moved run, after its kept delta is written again with this build's
/// ids, runs, and finds it equal.
#[test]
fn a_moved_kept_run_compares_equal_under_the_check_cutoff() {
    let directory = scratch("check-cutoff-move");
    move_program(&directory);
    let cache = directory.join("cache");
    let build = |timings: &Path| -> Output {
        let mut command = cutoff_command(&directory, &cache, "", true, Some(timings));
        command.args(["build", "main.lsc", "-o", "out"]);
        output_of(&mut command)
    };
    let cold = build(&directory.join("cold-timings.jsonl"));
    assert!(cold.status.success(), "the cold build failed:\n{}", printed(&cold));
    std::fs::write(directory.join("a/a.lsc"), move_grown()).unwrap();
    let grown_timings = directory.join("grown-timings.jsonl");
    let grown = build(&grown_timings);
    assert!(grown.status.success(), "the grown build failed:\n{}", printed(&grown));
    assert!(logged(&grown, "hit").contains(&"b".to_string()), "b checked again: {}", printed(&grown));
    let (before, after) = (bases_of(&cold), bases_of(&grown));
    assert_eq!(before.len(), 3, "main, a and b: {}", module_bases(&cold));
    assert_ne!(before[2], after[2], "b's base did not move, so the test shows nothing: {before:?} {after:?}");
    assert!(!text(&grown.stderr).contains("CHECK-CUTOFF-MISMATCH"), "{}", printed(&grown));
    let record = std::fs::read_to_string(&grown_timings).unwrap();
    assert!(cutoff_field(&record, "check_cutoff_compared") > 0, "the grown build's record: {record}");
    assert_eq!(cutoff_field(&record, "check_cutoff_mismatch"), 0, "the grown build's record: {record}");
}

/// The check digest reuse's line (`check digest reuse: <mode>, <r> of <g>
/// groups reused, <c> compared, <d> differ`), as its four numbers.
fn digest_reuse(output: &Output) -> (usize, usize, usize, usize) {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: check digest reuse: "))
        .unwrap_or_else(|| panic!("no digest reuse line: {err}"));
    let numbers: Vec<usize> = line
        .split(|c: char| !c.is_ascii_digit())
        .filter(|word| !word.is_empty())
        .map(|word| word.parse().unwrap())
        .collect();
    assert_eq!(numbers.len(), 4, "{line}");
    (numbers[0], numbers[1], numbers[2], numbers[3])
}

/// 16. The check cache's content digests are reused between builds
///     (compiler/lsc/check_digest_reuse.lsc): a string edit in main.lsc
///     reuses every group's but main's, and an edit in `a` that only the link writes into
///     `b` (a defaulted parameter b's call now leaves out: `filled_owners`
///     and `filled_left_out` on b's call, b's file untouched) reuses none
///     of b's. `verify` (each step's second build) works out every group
///     again and fails where a reused one differs, so a reuse key that
///     missed the link's write fails the step.
#[test]
fn a_link_write_from_another_module_moves_an_untouched_modules_content() {
    let dir = scratch("check-digest-reuse");
    program(&dir);
    let cold = step(&dir);
    let (reused, groups, _, differ) = digest_reuse(&cold.on);
    assert!(groups >= 3, "a, b and main: {}", text(&cold.on.stderr));
    assert_eq!((reused, differ), (0, 0), "a cold build reuses nothing: {}", text(&cold.on.stderr));
    // A string edit in main.lsc: every group but main's is reused (a build
    // with no edit takes the kept executable and checks nothing).
    edit(&dir, "main.lsc", "\"shown\"", "\"shown again\"");
    let again = step(&dir);
    let (reused, groups_again, _, differ) = digest_reuse(&again.on);
    assert_eq!(groups_again, groups);
    assert_eq!(
        (reused, differ),
        (groups - 1, 0),
        "every group but main's is reused: {}",
        text(&again.on.stderr)
    );
    edit(
        &dir,
        "a/a.lsc",
        "pub fn scale(n: int in 0..100) -> int in 0..200:\n  n * 2",
        "pub fn scale(n: int in 0..100, k: int in 0..2 = 2) -> int in 0..200:\n  n * k",
    );
    let filled = step(&dir);
    assert!(filled.misses.contains(&"b".to_string()), "b misses: {}", text(&filled.on.stderr));
    let (reused, groups_filled, _, differ) = digest_reuse(&filled.on);
    assert_eq!(differ, 0, "{}", text(&filled.on.stderr));
    // a's group is worked out again (its file changed), and so are b's and
    // main's, whose links now fill the default their calls leave out.
    assert!(reused + 3 <= groups_filled, "a, b and main reuse nothing: {}", text(&filled.on.stderr));
    // An item added above `Point` in a, whose field default b's `a.Point(x:
    // 1)` reads (`defaults`: a node of a's slot), b's file untouched
    // (Nov 26). Each way must agree, `verify` included.
    edit(&dir, "a/a.lsc", "pub struct Point:", "pub fn above() -> int:\n  1\n\npub struct Point:");
    let above = step(&dir);
    let (_, _, _, differ) = digest_reuse(&above.on);
    assert_eq!(differ, 0, "{}", text(&above.on.stderr));
    let (_, _, compared, differ) = digest_reuse(&build_with(&dir, "verify", &[]));
    assert_eq!(differ, 0);
    assert!(compared >= 1, "verify compares the reused groups");
}

/// 17. Only an outer reference moves (a Nov 26 case): b's literal `a.Point(x: 1)` leaves two
///     defaulted fields out, so the check's start appends their copies past
///     every slot (`expandSpreads`, typer_spreads.lsc) and points b's
///     literal at them. a, before b, gains 120 such literals:
///     its copies grow past a granule of the appended sections
///     (`appendedSection`), so b's copies move past the slots, while b's
///     file, its link and its typer entries stay as they were, and the
///     link's keys and `link_after` do not see it (`expandSpreads` runs
///     after the link). Once only b's outer references (check_digest_reuse.lsc,
///     `checkGroupOuterDigest`) moved, and they made b's slot be worked
///     out again; without them `verify` found b's reused digest stale. Now
///     an id in an appended section is written by its section and its
///     place there (check_state.lsc, `csPutNode`'s tag 4), so b's digest
///     does not move, b's group is reused, and `verify` works it out again
///     and finds it the same.
#[test]
fn a_default_copy_moved_by_an_earlier_module_moves_an_untouched_modules_content() {
    let dir = scratch("check-digest-reuse-outer");
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::create_dir_all(dir.join("b")).unwrap();
    let a = "pub struct Point:\n  x: int in 0..1000\n  y: int = 3\n  z: int = 5\n\npub fn first() -> int:\n  Point(x: 2).x\n";
    std::fs::write(dir.join("a/a.lsc"), a).unwrap();
    std::fs::write(dir.join("b/b.lsc"), "import a\n\npub fn made() -> int:\n  a.Point(x: 1).z\n").unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "import a\nimport b\n\nfn main[log]():\n  log(f'${a.first()} ${b.made()} shown')\n",
    )
    .unwrap();
    let first = step(&dir);
    assert!(first.on.status.success(), "{}", text(&first.on.stderr));
    edit(&dir, "main.lsc", "shown", "shown again");
    let again = step(&dir);
    let (reused, groups, _, differ) = digest_reuse(&again.on);
    assert_eq!(
        (reused, differ),
        (groups - 1, 0),
        "every group but main's is reused: {}",
        text(&again.on.stderr)
    );
    let literals: Vec<String> = (0..120).map(|k| format!("Point(x: {k})")).collect();
    // A body edit: no item added, so no other module's link key moves.
    edit(&dir, "a/a.lsc", "  Point(x: 2).x\n", &format!("  ps = [{}]\n  ps.length()\n", literals.join(", ")));
    let grown = step(&dir);
    assert!(grown.on.status.success(), "{}", text(&grown.on.stderr));
    // What the test rests on: b's link is kept (its key did not move), so
    // only its outer references can make its slot be worked out again.
    let grown_err = text(&grown.on.stderr);
    assert!(
        grown_err.contains("lsc build: link cache hit b"),
        "b's link moved, so the test shows nothing: {grown_err}"
    );
    assert!(grown_err.contains("lsc build: link cache miss a"), "a's link is linked again: {grown_err}");
    let (reused, _, _, differ) = digest_reuse(&grown.on);
    assert_eq!(differ, 0, "{}", text(&grown.on.stderr));
    // a's group is worked out again (its file changed); main's and b's are
    // reused. b's copies moved past the slots, but its content writes an
    // id in an appended section by that section and its place there
    // (check_state.lsc, `csPutNode`'s tag 4), as a replay moves it, so
    // only an outer reference that names another place moves b's slot.
    assert_eq!(reused, 2, "main's and b's groups are reused: {}", text(&grown.on.stderr));
    // The step's `verify` build reused them too, and worked each reused
    // group out again and compared it: none differs, and `step` found its
    // bytes a build's without the cache.
    let (v_reused, _, v_compared, v_differ) = digest_reuse(&grown.verify);
    assert_eq!(v_reused, 2, "verify reused main's and b's groups: {}", text(&grown.verify.stderr));
    assert_eq!((v_compared, v_differ), (v_reused, 0), "{}", text(&grown.verify.stderr));
    // Under `verify`, every reused group is worked out again and compared.
    let verified = build_with(&dir, "verify", &[]);
    assert!(verified.status.success(), "{}", text(&verified.stderr));
}

/// 18. A reused digest that differs: with the kept
///     parts read back as zeros and every reused group worked out again
///     (`LSC_TEST_CHECK_VERIFY=digest-tamper`), `on` warns, works out every
///     group afresh, logs what it found and builds what a build without the
///     cache builds; `LSC_CHECK_DIGEST_REUSE=verify` fails the build.
#[test]
fn a_reused_digest_that_differs_is_worked_out_afresh_and_fails_verify() {
    let dir = scratch("check-digest-reuse-differs");
    program(&dir);
    for way in ["tamper", "tamperv", "off"] {
        let made = build_with(&dir, way, &[]);
        assert!(made.status.success(), "{way}: {}", text(&made.stderr));
    }
    edit(&dir, "main.lsc", "\"shown\"", "\"shown again\"");
    let tampered = build_with(&dir, "tamper", &[]);
    let err = text(&tampered.stderr);
    assert!(tampered.status.success(), "{err}");
    let warning =
        err.lines().find(|l| l.starts_with("lsc build: warning: lsc's check digest reuse: ")).unwrap_or("");
    assert!(!warning.is_empty(), "{err}");
    let line = err.lines().find(|l| l.starts_with("lsc build: check digest reuse: ")).unwrap_or("");
    assert!(line.ends_with("differ, every group worked out afresh"), "{line}");
    let (reused, _, compared, differ) = digest_reuse(&tampered);
    assert!(reused >= 1 && compared == reused && differ == reused, "{line}");
    let off = build_with(&dir, "off", &[]);
    let bytes = |way: &str| std::fs::read(dir.join(format!("out-{way}/out"))).unwrap();
    assert!(bytes("tamper") == bytes("off"), "the afresh build gave other bytes: {err}");
    assert_eq!(printed(&tampered), printed(&off), "the afresh build printed otherwise");
    let failed = build_with(&dir, "tamperv", &[]);
    assert!(!failed.status.success(), "verify passed a stale digest");
    assert!(
        text(&failed.stderr).contains("error: LSC_CHECK_DIGEST_REUSE=verify: "),
        "{}",
        text(&failed.stderr)
    );
}

/// 19. A hidden module's lines are its own file's (link.lsc, `pushHidden`:
///     first line 1), not the joined text's, so its line 71 sits, by number
///     alone, inside whichever file of the program holds line 71. A folder's
///     root module keeps its files in a row, so a line added to its first
///     test file moves the second's first line. Counted from that file
///     (`csFileLine`), the hidden `proc` module's content moved while its
///     reuse key held, and `verify` found its reused groups stale (a
///     `lsc check --tests` of a folder of several test files, Nov 29). Its
///     lines are now written as they are (check_cache.lsc, `csNodeLine`).
#[test]
fn a_line_added_to_a_root_test_file_keeps_a_hidden_modules_reused_content() {
    let dir = scratch("check-digest-reuse-hidden-lines");
    let folder = dir.join("tests");
    std::fs::create_dir_all(folder.join("lib")).unwrap();
    std::fs::write(folder.join("lib/lib.lsc"), "pub fn twice(n: int in 0..100) -> int in 0..200:\n  n * 2\n")
        .unwrap();
    std::fs::write(
        folder.join("a.test.lsc"),
        "import lib\nimport lsc/testing.{expect}\n\ndescribe \"a\":\n  it \"doubles\":\n    expect(lib.twice(2) == 4, \"twice\")!\n",
    )
    .unwrap();
    // The second file calls `proc.output`, so the link adds the hidden
    // `proc` module.
    std::fs::write(
        folder.join("b.test.lsc"),
        "import lsc/testing.{expect}\n\nfn run[proc](argv: List<str>) -> int:\n  r <= proc.output(\"/bin/true\", args: argv, timeout_ms: 1000)\n  if r is IoError: return 1\n  r.status\n\ndescribe \"b\":\n  it \"runs\" [proc]:\n    n <= run([\"a\"])\n    expect(n == 0, \"ran\")!\n",
    )
    .unwrap();
    let check = || {
        let mut command = lsc_command();
        command
            .current_dir(&folder)
            .env("LSC_CHECK_RELOCATE", "on")
            .env("LSC_CHECK_DIGEST_REUSE", "verify")
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_LINK_CODECS")
            .env_remove("LSC_CHECK_CACHE")
            .env_remove("LSC_CHECK_END_KEPT")
            .env_remove("LSC_CHECK_DECL_KEYS")
            .env_remove("LSC_CHECK_FILE_GROUPS")
            .env_remove("LSC_CHECK_CODEC_UNIT")
            .env_remove("LSC_CHECK_RUN_MAX")
            .env_remove("LSC_TEST_CHECK_GROUP_FLOOR")
            .env_remove("LSC_TEST_CHECK_VERIFY")
            .args(["check", "--tests", "."]);
        command.checked_output()
    };
    let reuse = |output: &Output| -> Vec<usize> {
        let err = text(&output.stderr);
        let line = err
            .lines()
            .find_map(|line| line.strip_prefix("lsc check: check digest reuse: verify, "))
            .unwrap_or_else(|| panic!("no digest reuse line: {err}"));
        line.split(|c: char| !c.is_ascii_digit())
            .filter(|w| !w.is_empty())
            .map(|w| w.parse().unwrap())
            .collect()
    };
    let cold = check();
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let groups = reuse(&cold)[1];
    assert!(groups >= 4, "a and b, lib, lsc/testing and proc: {}", text(&cold.stderr));
    for file in ["a.test.lsc", "b.test.lsc"] {
        edit(&folder, file, "\n\ndescribe", "\n\n\ndescribe");
        let again = check();
        // `verify` fails the check where a reused group differs.
        assert!(again.status.success(), "a line added to {file}: {}", text(&again.stderr));
        let found = reuse(&again);
        assert_eq!(
            found,
            vec![groups - 1, groups, groups - 1, 0],
            "every group but the root's is reused: {}",
            text(&again.stderr)
        );
    }
}

const NAMES_OPTS: &str = "@declares(kind: \"k\")
pub fn declare(name: str) -> str:
  name

@reads(kinds: [\"k\"])
pub fn read(name: str) -> str:
  name

@declares(kind: \"j\")
pub fn declareJ(name: str) -> str:
  name

@reads(kinds: [\"j\"])
pub fn readJ(name: str) -> str:
  name

pub fn names() -> str:
  declare(\"a\") + declare(\"b\") + declareJ(\"c\")
";

const NAMES_USE: &str = "import opts

pub fn go() -> str:
  opts.read(\"a\")
";

const NAMES_MAIN: &str = "import opts
import use

fn main[log]():
  log(opts.names() + use.go())
";

fn names_rule_program(directory: &Path) {
    for (file, source) in
        [("opts/opts.lsc", NAMES_OPTS), ("use/use.lsc", NAMES_USE), ("main.lsc", NAMES_MAIN)]
    {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
}

/// The declared-names
/// join (compiler/lsc/declared_names.lsc) reads `typer.all_calls`, which a
/// kept module's run restores. A declaration taken out of `opts` while
/// `use`, the reader, is kept gives the error a cache-off check gives, and
/// only `opts` is checked again.
#[test]
fn a_declaration_removed_while_its_reader_is_kept_gives_the_error() {
    let directory = scratch("names-declared");
    names_rule_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", printed(&cold.on));
    edit(&directory, "opts/opts.lsc", "declare(\"a\") + ", "declare(\"z\") + ");
    let removed = step(&directory);
    assert!(!removed.on.status.success(), "a read nothing declares checked");
    assert!(
        printed(&removed.on).contains("`read(\"a\")` reads a k, but nothing in this program declares `a`"),
        "{}",
        printed(&removed.on)
    );
    // Only `opts` is checked again; `use` replays with main.lsc's run.
    assert_eq!(removed.misses, names(&["opts"]), "hits {:?}", removed.hits);
}

/// The other side: a read added in `use` while `opts`, which declares, is
/// kept.
#[test]
fn a_read_added_while_the_declaring_module_is_kept_gives_the_error() {
    let directory = scratch("names-read");
    names_rule_program(&directory);
    let cold = step(&directory);
    assert!(cold.on.status.success(), "{}", printed(&cold.on));
    edit(&directory, "use/use.lsc", "opts.read(\"a\")", "opts.read(\"a\") + opts.read(\"q\")");
    let added = step(&directory);
    assert!(!added.on.status.success(), "a read nothing declares checked");
    assert!(
        printed(&added.on).contains("`read(\"q\")` reads a k, but nothing in this program declares `q`"),
        "{}",
        printed(&added.on)
    );
    assert!(
        added.hits.contains(&"opts".to_string()),
        "opts was not kept: {:?} / {:?}",
        added.hits,
        added.misses
    );
    assert!(!added.misses.contains(&"opts".to_string()), "opts was checked again: {:?}", added.misses);
}

/// A read of a name another module declares with another kind gives the
/// declaration's place as a note in that module's file, not a line of the
/// joined text.
#[test]
fn a_wrong_kind_names_its_declaration_in_its_own_file() {
    let directory = scratch("names-note");
    names_rule_program(&directory);
    edit(&directory, "use/use.lsc", "opts.read(\"a\")", "opts.readJ(\"a\")");
    let wrong = step(&directory);
    assert!(!wrong.on.status.success(), "a read of another kind checked");
    let shown = printed(&wrong.on);
    assert!(
        shown.contains("`readJ(\"a\")` reads a j, but `a` is declared as a k: read it with `read(\"a\")`"),
        "{shown}"
    );
    // `declare("a")` is line 18 of NAMES_OPTS.
    assert!(shown.contains("note: opts/opts.lsc:18:"), "{shown}");
    assert!(shown.contains(": `a` is declared here, with `declare`"), "{shown}");
}

/// The struct form finds a `values` struct's defaulted fields by its own
/// name, not only its place. `other` has a struct `Given` at the same
/// line and column as main.lsc's, whose `dry_run` has a default; main's
/// `dry_run` has none and nothing declares it, so the call is an error.
const FIELDS_OTHER: &str = "// A struct at the same place as main.lsc's.

pub struct Given:
  dry_run: str = \"\"
";

const FIELDS_MAIN: &str = "import other

pub struct Given:
  dry_run: str

@declares(kind: \"k\")
fn declare(name: str) -> str:
  name

struct Codec<T>:
  sample: List<T>

fn codecOf<T>() -> Codec<T>:
  Codec(sample: [])

@reads(fields_of: \"codec\", types: {str: \"k\"})
fn values<T>(codec: Codec<T>) -> str:
  \"\"

fn main[log]():
  c: Codec<Given> = codecOf()
  o = other.Given()
  log(declare(\"x\") + values(c) + o.dry_run)
";

#[test]
fn a_values_struct_is_told_from_another_modules_at_the_same_place() {
    let directory = scratch("names-fields-place");
    for (file, source) in [("other/other.lsc", FIELDS_OTHER), ("main.lsc", FIELDS_MAIN)] {
        std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
        std::fs::write(directory.join(file), source).unwrap();
    }
    let checked = step(&directory);
    assert!(!checked.on.status.success(), "a field nothing declares checked");
    let shown = printed(&checked.on);
    assert!(
        shown.contains(
            "`values` reads field `Given.dry_run` as a k, but nothing in this program declares `dry-run` or `dry_run`"
        ),
        "{shown}"
    );
}

/// A plain hit's largest tables
/// wait for the next barrier, where they go in one task a table. Here a
/// batch of hits (a, deferred) is followed by a miss (b, edited), which
/// the barrier must see whole: its check, and the delta it keeps, must be
/// what a serial replay gives. The next build replays b's kept delta, and
/// each step's `verify` build checks every run again and compares, so a
/// barrier that let the miss see tables without the batch fails here,
/// with jobs (a kept job's merge after the batch) and without. The same
/// steps under `LSC_CHECK_REPLAY=verify` compare the tasks' tables with
/// the same applied one after another, and under `serial`, the kill
/// switch, give the same.
#[test]
fn a_miss_after_a_batch_of_deferred_hits_sees_every_table() {
    for (label, on_way, verify_way) in [("serial jobs", "on", "verify"), ("kept jobs", "kept", "jobs")] {
        let dir = scratch(&format!("replay-barrier-{}", label.replace(' ', "-")));
        move_program(&dir);
        let cold = step_ways(&dir, on_way, verify_way, &[]);
        assert!(cold.on.status.success(), "{label}: {}", text(&cold.on.stderr));
        // b misses after a hit; main hits after it.
        edit(&dir, "b/b.lsc", "\"b\"", "\"bx\"");
        let missed = step_ways(&dir, on_way, verify_way, &[]);
        assert!(missed.misses.contains(&"b".to_string()), "{label}: b kept: {}", text(&missed.on.stderr));
        assert!(
            missed.hits.contains(&"a".to_string()),
            "{label}: a checked again: {}",
            text(&missed.on.stderr)
        );
        // A barrier that held never falls back to checking every run again.
        assert!(!text(&missed.on.stderr).contains("check replay:"), "{label}: {}", text(&missed.on.stderr));
        // b's kept delta, made after the barrier, is replayed and compared.
        edit(&dir, "main.lsc", "a.first(3)", "a.first(4)");
        let replayed = step_ways(&dir, on_way, verify_way, &[]);
        assert!(
            replayed.hits.contains(&"b".to_string()),
            "{label}: b checked again: {}",
            text(&replayed.on.stderr)
        );
        assert!(
            !text(&replayed.on.stderr).contains("check replay:"),
            "{label}: {}",
            text(&replayed.on.stderr)
        );
    }
    let dir = scratch("replay-barrier-modes");
    move_program(&dir);
    for way in ["replayverify", "replayserial"] {
        let built = build_with(&dir, way, &[]);
        assert!(built.status.success(), "{way}: {}", text(&built.stderr));
    }
    edit(&dir, "b/b.lsc", "\"b\"", "\"bx\"");
    for way in ["replayverify", "replayserial"] {
        let built = build_with(&dir, way, &[]);
        assert!(built.status.success(), "{way}: {}", text(&built.stderr));
        assert!(!text(&built.stderr).contains("check replay:"), "{way}: {}", text(&built.stderr));
        assert!(
            logged(&built, "hit").contains(&"a".to_string()),
            "{way}: a checked again: {}",
            text(&built.stderr)
        );
    }
    // An edit of main alone, so the build cache misses and the check runs:
    // a and b hit and defer, and main's miss runs the barrier. There
    // `verify` fails where the tables differ, and a table that does not
    // read back checks every run again.
    edit(&dir, "main.lsc", "a.first(3)", "a.first(4)");
    let skewed = build_with(&dir, "replayskew@replayverify", &[]);
    assert!(!skewed.status.success(), "replayskew built: {}", text(&skewed.stderr));
    assert!(
        text(&skewed.stderr).contains("LSC_CHECK_REPLAY=verify: the tables applied in tasks differ"),
        "replayskew: {}",
        text(&skewed.stderr)
    );
    let bad = build_with(&dir, "replaybad@replayverify", &[]);
    assert!(bad.status.success(), "replaybad: {}", text(&bad.stderr));
    assert!(
        text(&bad.stderr)
            .contains("check replay: a deferred table did not read back: every run is checked again"),
        "replaybad: {}",
        text(&bad.stderr)
    );
}

/// A plain hit jumps over its deferred
/// tables by their lengths, so a bad one is first read at the barrier.
/// There it must do what an unreadable entry does at its run: every run
/// is checked again and kept anew, and the bad entry is removed, so the
/// next build replays the good ones with no fallback. Under `serial`, the
/// kill switch, the same entry is read whole at its run and is unreadable
/// there.
#[test]
fn a_bad_deferred_table_found_at_the_barrier_removes_its_entry() {
    for way in ["plainhits", "plainserial"] {
        let dir = scratch(&format!("sized-bad-{way}"));
        move_program(&dir);
        // Every entry this build keeps has a bad ranges table.
        let cold = build_with(&dir, &format!("sizedbad@{way}"), &[]);
        assert!(cold.status.success(), "{way}: {}", text(&cold.stderr));
        // Every file the cold build kept, as it kept it.
        let kept: std::collections::HashMap<PathBuf, Vec<u8>> =
            sized_bad_files(&dir.join(format!("cache-{way}")))
                .into_iter()
                .map(|path| {
                    let bytes = std::fs::read(&path).unwrap_or_default();
                    (path, bytes)
                })
                .collect();
        // An edit of main alone: a and b hit, and main's miss runs the barrier.
        edit(&dir, "main.lsc", "a.first(3)", "a.first(4)");
        let found = build_with(&dir, way, &[]);
        assert!(found.status.success(), "{way}: {}", text(&found.stderr));
        let said = text(&found.stderr);
        if way == "plainhits" {
            // Each bad entry is named with its run and its table, and is
            // gone: its file now holds the entry kept anew, not the bad one.
            let removed: Vec<&str> = said
                .lines()
                .filter(|line| line.contains("its ranges table does not read back ("))
                .filter_map(|line| line.split(" (").nth(1)?.split("): it is removed").next())
                .collect();
            assert!(!removed.is_empty(), "{way}: no entry removed: {said}");
            assert!(said.contains("check entry of a: its ranges table"), "{way}: {said}");
            for path in removed {
                let was = kept.get(Path::new(path)).unwrap_or_else(|| panic!("{way}: {path} not kept cold"));
                let now = std::fs::read(path).unwrap_or_default();
                assert!(&now != was, "{way}: {path} still holds the bad entry");
            }
            assert!(
                said.contains("check replay: a deferred table did not read back: every run is checked again"),
                "{way}: {said}"
            );
        } else {
            assert!(said.contains("unreadable at byte"), "{way}: {said}");
        }
        // The entries kept anew are good: the next build replays them.
        edit(&dir, "main.lsc", "a.first(4)", "a.first(5)");
        let again = build_with(&dir, way, &[]);
        assert!(again.status.success(), "{way}: {}", text(&again.stderr));
        assert!(!text(&again.stderr).contains("check replay:"), "{way}: {}", text(&again.stderr));
        assert!(!text(&again.stderr).contains("unreadable"), "{way}: {}", text(&again.stderr));
        assert!(
            logged(&again, "hit").contains(&"a".to_string()),
            "{way}: a checked again: {}",
            text(&again.stderr)
        );
    }
}

/// Every file under `directory`.
fn sized_bad_files(directory: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![directory.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

/// The `lsc check: closure <module> <digest> ...` lines a check printed
/// under `LSC_CHECK_ACROSS=count`, as (module, digest, the rest).
fn closure_lines(output: &Output) -> Vec<(String, String, String)> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc check: closure "))
        .map(parse_closure_line)
        .collect()
}

/// A closure line's text after `lsc check: closure `, as (module, digest,
/// the rest). The digest is the words between the module and ` modules=`,
/// not one word: lsc's output scrub (lib/scrub, `inDigest`) takes a 16-hex
/// word that holds a Luhn-valid issuer run of digits for a card and prints
/// `adc(secret: card)` in its place, so a digest can hold a space
/// (tests/secret_scan.rs: cards glued to a hex word shorter than 32 are
/// still a card). Which digest does that depends on lsc's identity, so on
/// the commit: CI at c6c4702c failed this test in both runs, and no run
/// before or after did.
fn parse_closure_line(rest: &str) -> (String, String, String) {
    let (head, tail) = rest.split_once(" modules=").unwrap_or((rest, ""));
    let (module, digest) = head.split_once(' ').unwrap_or((head, ""));
    (module.to_string(), digest.to_string(), format!("modules={tail}"))
}

#[test]
fn a_closure_line_whose_digest_the_scrub_took_for_a_card_still_parses() {
    let plain = parse_closure_line("b 0123456789abcdef modules=2 fallback=none env=0");
    assert_eq!(plain, ("b".into(), "0123456789abcdef".into(), "modules=2 fallback=none env=0".into()));
    assert!(closure_digest_ok(&plain.1));
    let scrubbed = parse_closure_line("b adc(secret: card) modules=2 fallback=none env=0");
    assert_eq!(scrubbed, ("b".into(), "adc(secret: card)".into(), "modules=2 fallback=none env=0".into()));
    assert!(closure_digest_ok(&scrubbed.1));
    for refused in [
        "not a digest",
        "0123",
        "not a digest(secret: card)",
        "(secret: card) junk",
        "0123456789abcdef(secret: card)",
        "(secret: card)(secret: card)",
        "",
    ] {
        assert!(!closure_digest_ok(refused), "{refused:?} was taken for a digest");
    }
    assert!(closure_digest_ok("(secret: card)") && closure_digest_ok("a(secret: card)bc"));
}

/// Whether `digest` is what a closure line prints for a digest: 16 hex
/// digits, or, where the output scrub took a run of 13 to 16 of them for a
/// card, one `(secret: card)` with at most 3 hex digits around it.
fn closure_digest_ok(digest: &str) -> bool {
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    if digest.len() == 16 && hex(digest) {
        return true;
    }
    match digest.split_once(SCRUBBED_CARD) {
        Some((before, after)) => hex(before) && hex(after) && before.len() + after.len() <= 3,
        None => false,
    }
}

/// `LSC_CHECK_ACROSS=count` (compiler/lsc/check_closure.lsc) prints one closure line per module and
/// otherwise checks as `on` does. A module's digest leaves out where it sits,
/// so `a` gives the same digest in a second program whose root pushes it to
/// later lines, and `b`, which imports `a`, counts two modules.
#[test]
fn count_prints_a_position_free_closure_line_per_module() {
    let directory = scratch("closure-count");
    program(&directory);
    let counted = check_with_env(&directory, "on", &[], &[("LSC_CHECK_ACROSS", "count")]);
    assert!(counted.status.success(), "{}", text(&counted.stderr));
    // Against `on` under the same cache mode: the same messages and status.
    let plain = check_with(&directory, "on", &[]);
    assert_eq!(check_printed(&counted), check_printed(&plain), "count changed what the check prints");
    assert_eq!(counted.status.code(), plain.status.code(), "count changed the check's status");
    let lines = closure_lines(&counted);
    let names: Vec<&str> = lines.iter().map(|(m, _, _)| m.as_str()).collect();
    assert!(names.contains(&"(root)") && names.contains(&"a") && names.contains(&"b"), "{lines:?}");
    let b = lines.iter().find(|(m, _, _)| m == "b").unwrap();
    assert!(b.2.starts_with("modules=2 "), "b imports a: {b:?}");
    for (_, digest, rest) in &lines {
        assert!(closure_digest_ok(digest), "{lines:?}");
        assert!(rest.contains(" fallback=") && rest.contains(" env="), "{lines:?}");
    }
    // A second program: its root's extra lines move `a` and `b` to later lines.
    let other = scratch("closure-count-other");
    program(&other);
    let main = std::fs::read_to_string(other.join("main.lsc")).unwrap();
    std::fs::write(other.join("main.lsc"), format!("// a\n// longer\n// root\n\n{main}")).unwrap();
    let moved = check_with_env(&other, "on", &[], &[("LSC_CHECK_ACROSS", "count")]);
    assert!(moved.status.success(), "{}", text(&moved.stderr));
    let digest_of = |lines: &[(String, String, String)], module: &str| -> String {
        lines.iter().find(|(m, _, _)| m == module).map(|(_, d, _)| d.clone()).unwrap_or_default()
    };
    let moved_lines = closure_lines(&moved);
    assert_eq!(digest_of(&lines, "a"), digest_of(&moved_lines, "a"), "a's closure moved with its lines");
    assert_eq!(digest_of(&lines, "b"), digest_of(&moved_lines, "b"), "b's closure moved with its lines");
    assert_ne!(digest_of(&lines, "(root)"), digest_of(&moved_lines, "(root)"), "the roots differ");
}

const CLOSURE_SHAPES: &str = "pub struct Point:
  x: int
  y: int = 2
";

const CLOSURE_EARLY: &str = "import lsc/json
import shapes

pub fn greet() -> str:
  r = json.encode<shapes.Point>(shapes.Point(x: 1))
  if r is str: return r
  \"failed\"
";

const CLOSURE_MID: &str = "import early
import shapes

pub fn both() -> str:
  early.greet() + shapes.Point(x: 3).x.text()
";

/// A program whose root is `main`, over `shapes`, `early` (which encodes
/// a `shapes.Point`) and `mid` (which imports both).
fn closure_program(name: &str, main: &str) -> PathBuf {
    let directory = scratch(name);
    for (module, body) in [("shapes", CLOSURE_SHAPES), ("early", CLOSURE_EARLY), ("mid", CLOSURE_MID)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    directory
}

/// The rest of module `module`'s closure line (`modules=… fallback=… env=…`)
/// and its digest, under `LSC_CHECK_ACROSS=count`.
fn closure_of(directory: &Path, module: &str) -> (String, String) {
    closure_of_with(directory, module, &[])
}

/// `closure_of`, with `env` set on the check too.
fn closure_of_with(directory: &Path, module: &str, env: &[(&str, &str)]) -> (String, String) {
    let mut all = vec![("LSC_CHECK_ACROSS", "count")];
    all.extend_from_slice(env);
    let output = check_with_env(directory, "on", &[], &all);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let lines = closure_lines(&output);
    let (_, digest, rest) =
        lines.iter().find(|(m, _, _)| m == module).unwrap_or_else(|| panic!("no {module} line: {lines:?}"));
    (digest.clone(), rest.clone())
}

/// The detectors' values, each against a
/// program that differs only in what that detector reads, and the
/// digest's independence of the order the loader takes the modules in.
#[test]
fn count_names_each_detector_and_an_order_free_digest() {
    // `early` requests a codec. With no other request outside its
    // closure, no `codec`; with the root's own, no `codec` either, since
    // each module's calls name entries of its own (`LSC_CODEC_PER_MODULE`),
    // and `codec` under the kill switch, which numbers them across the
    // program.
    let quiet = closure_program("closure-quiet", "import early\n\nfn main[log]():\n  log(early.greet())\n");
    let (_, rest) = closure_of(&quiet, "early");
    assert!(rest.contains(" fallback=none "), "{rest}");
    assert!(rest.ends_with(" env=0"), "{rest}");
    let coded = closure_program(
        "closure-coded",
        "import lsc/json\nimport early\nimport shapes\n\nfn main[log]():\n  r = json.encode<shapes.Point>(shapes.Point(x: 9))\n  if r is str: log(r)\n  log(early.greet())\n",
    );
    let (_, rest) = closure_of(&coded, "early");
    assert!(!rest.contains("codec"), "early's calls name its own entries: {rest}");
    let numbered = closure_program(
        "closure-coded-numbered",
        "import lsc/json\nimport early\nimport shapes\n\nfn main[log]():\n  r = json.encode<shapes.Point>(shapes.Point(x: 9))\n  if r is str: log(r)\n  log(early.greet())\n",
    );
    let (_, rest) = closure_of_with(&numbered, "early", &[("LSC_CODEC_PER_MODULE", "off")]);
    assert!(rest.contains("codec"), "the root's request outside early's closure: {rest}");
    // `env.with` in the root sets env's bit 1 on every line.
    let env = closure_program(
        "closure-env",
        "import early\n\nfn show[env, log]():\n  log(early.greet())\n\nfn main[env, log]():\n  show[env.with([\"A=b\"]), log]()\n",
    );
    let (_, rest) = closure_of(&env, "early");
    assert!(rest.ends_with(" env=1"), "{rest}");
    // A root that declares `greet` too: `leaks` on early's line.
    let leaking = closure_program(
        "closure-leaks",
        "import early\n\nfn greet() -> str:\n  \"root\"\n\nfn main[log]():\n  log(early.greet() + greet())\n",
    );
    let (_, rest) = closure_of(&leaking, "early");
    assert!(rest.contains("leaks"), "{rest}");
    // The root's own line never fires `leaks` (it is the root).
    let (_, root_rest) = closure_of(&leaking, "(root)");
    assert!(!root_rest.contains("leaks"), "{root_rest}");
    // A typed route fires `routes`, program-wide.
    let routed = closure_program(
        "closure-routes",
        "import lsc/web\nimport early\n\nstruct Acked:\n  acked: int\n\n@route(post: \"/v1/ack\", reply: Acked)\nstruct AckAsk:\n  lane: str\n\nfn main[log, clock, net]():\n  c = web.Client(host: \"127.0.0.1\", port: 8490, token: \"\")\n  got <= web.call<AckAsk>(c, AckAsk(lane: \"x\"), timeout_ms: 1000)\n  if got is Acked: log(got.acked)\n  log(early.greet())\n",
    );
    let (_, rest) = closure_of(&routed, "early");
    assert!(rest.contains("routes"), "{rest}");
    let (_, rest) = closure_of(&quiet, "early");
    assert!(!rest.contains("routes"), "no route, no `routes`: {rest}");
    // Two roots that reach `shapes`, `early` and `mid` in another order
    // give `mid` the same digest.
    let first = closure_program(
        "closure-order-a",
        "import shapes\nimport early\nimport mid\n\nfn main[log]():\n  log(mid.both() + early.greet() + shapes.Point(x: 1).x.text())\n",
    );
    let second = closure_program("closure-order-b", "import mid\n\nfn main[log]():\n  log(mid.both())\n");
    let (a, _) = closure_of(&first, "mid");
    let (b, _) = closure_of(&second, "mid");
    assert_eq!(a, b, "mid's closure digest followed the loader's order");
}

const CODEC_ROOTS_SHAPES: &str = "pub struct Point:
  x: int
  y: int = 2

pub struct Tag:
  name: str
";

/// The library both roots hold: two encodes and a decode, of types the
/// roots request too.
const CODEC_ROOTS_LIB: &str = "import lsc/json
import shapes

pub fn trip() -> str:
  a = json.encode<shapes.Point>(shapes.Point(x: 1))
  t = json.encode<shapes.Tag>(shapes.Tag(name: \"t\"))
  b = json.decode<shapes.Point>(\"{\\\"x\\\": 4}\")
  if a is str:
    if t is str:
      if b is shapes.Point:
        return a + t + b.x.text()
  \"failed\"
";

/// A program whose root is `main` over `shapes` and `lib`.
fn codec_roots_program(name: &str, main: &str) -> PathBuf {
    let directory = scratch(name);
    for (module, body) in [("shapes", CODEC_ROOTS_SHAPES), ("lib", CODEC_ROOTS_LIB)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    directory
}

/// Module `module`'s group contents (`check group content <module> group
/// <n> <hex>`, `LSC_TEST_CHECK_VERIFY=group-contents`), in order.
fn group_contents(output: &Output, module: &str) -> Vec<String> {
    let marker = format!("check group content {module} group ");
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.split_once(&marker).map(|(_, rest)| rest.to_string()))
        .collect()
}

/// The codec entries `lsc expand` prints whose names hold a module tag
/// other than the root's (`typed<Kind>TextM<tag>n<n>`; the root's tag is
/// the sha256 of the empty import path, e3b0c442), sorted.
fn library_codec_entries(directory: &Path) -> Vec<String> {
    let output = output_of(
        lsc_command()
            .current_dir(directory)
            .env_remove("LSC_CODEC_PER_MODULE")
            .args(["expand", "main.lsc", "--target", "wire"]),
    );
    assert!(output.status.success(), "lsc expand: {}", text(&output.stderr));
    let mut out: Vec<String> = text(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("fn typed"))
        .map(|rest| format!("typed{}", rest.split('(').next().unwrap_or("")))
        .filter(|name| entry_tag(name).is_some_and(|tag| tag != "e3b0c442"))
        .collect();
    out.sort();
    out
}

/// The module tag in a codec entry named per module, `typed<Stem>M<tag>n<n>`
/// (json_codec.lsc, `codecEntryTaggedName`), as `e3b0c442` of
/// `typedEncodeTextMe3b0c442n0`; none for any other name.
fn entry_tag(name: &str) -> Option<&str> {
    let head = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if head.len() == name.len() {
        return None;
    }
    let head = head.strip_suffix('n')?;
    let (stem, tag) = head.split_at(head.len().checked_sub(8)?);
    let stem = stem.strip_suffix('M')?;
    let hex = tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (stem.starts_with("typed") && hex).then_some(tag)
}

/// Codecs per module: a library's codec calls name entries of its own
/// (`typed<Kind>TextM<tag>n<n>`, modules.lsc, `codecRequest`), so under two
/// roots that request the same codec types in other orders, before the
/// library and beside it, its checked content (each group's, as linked) and
/// its entries' names are the same bytes, and `LSC_CHECK_ACROSS=count`
/// reports no `codec` channel for it. Under `LSC_CODEC_PER_MODULE=off`,
/// the kill switch, the program-wide numbering comes back: the library's
/// calls name entries numbered after the root's, so its content differs
/// between the two, and `count` says `codec`.
#[test]
fn a_librarys_codec_calls_name_the_same_entries_under_two_roots() {
    let first = codec_roots_program(
        "codec-roots-a",
        "import lsc/json\nimport lib\nimport shapes\n\nfn main[log]():\n  t = json.encode<shapes.Tag>(shapes.Tag(name: \"a\"))\n  if t is str: log(t)\n  p = json.encode<shapes.Point>(shapes.Point(x: 2))\n  if p is str: log(p)\n  log(lib.trip())\n",
    );
    let second = codec_roots_program(
        "codec-roots-b",
        "import lsc/json\nimport lib\nimport shapes\n\nfn main[log]():\n  p = json.encode<shapes.Point>(shapes.Point(x: 3))\n  if p is str: log(p)\n  d = json.decode<shapes.Point>(\"{\\\"x\\\": 5}\")\n  if d is shapes.Point: log(d.x)\n  t = json.encode<shapes.Tag>(shapes.Tag(name: \"b\"))\n  if t is str: log(t)\n  log(lib.trip())\n",
    );
    let run = |directory: &Path, per_module: Option<&str>| -> Output {
        let mut env = vec![("LSC_TEST_CHECK_VERIFY", "group-contents"), ("LSC_CHECK_ACROSS", "count")];
        if let Some(mode) = per_module {
            env.push(("LSC_CODEC_PER_MODULE", mode));
        }
        let output = check_with_env(directory, "on", &[], &env);
        assert!(output.status.success(), "{per_module:?}: {}", text(&output.stderr));
        output
    };
    let lib_rest = |output: &Output| -> String {
        let lines = closure_lines(output);
        lines
            .iter()
            .find(|(m, _, _)| m == "lib")
            .map(|(_, _, r)| r.clone())
            .unwrap_or_else(|| panic!("no lib line: {lines:?}"))
    };
    // The default: per-module entries.
    let a = run(&first, None);
    let b = run(&second, None);
    let a_lib = group_contents(&a, "lib");
    assert!(!a_lib.is_empty(), "no group content of lib: {}", text(&a.stderr));
    assert_eq!(a_lib, group_contents(&b, "lib"), "lib's checked content differs between the roots");
    assert!(!lib_rest(&a).contains("codec"), "{}", lib_rest(&a));
    assert!(!lib_rest(&b).contains("codec"), "{}", lib_rest(&b));
    let a_entries = library_codec_entries(&first);
    assert_eq!(a_entries.len(), 3, "lib's own entries: {a_entries:?}");
    assert_eq!(a_entries, library_codec_entries(&second), "lib's entries' names differ between the roots");
    // The kill switch: the program-wide numbering, in fresh caches.
    let first_off =
        codec_roots_program("codec-roots-a-off", &std::fs::read_to_string(first.join("main.lsc")).unwrap());
    let second_off =
        codec_roots_program("codec-roots-b-off", &std::fs::read_to_string(second.join("main.lsc")).unwrap());
    let a_off = run(&first_off, Some("off"));
    let b_off = run(&second_off, Some("off"));
    assert_ne!(
        group_contents(&a_off, "lib"),
        group_contents(&b_off, "lib"),
        "under LSC_CODEC_PER_MODULE=off lib's content is the same: the test no longer sees the channel"
    );
    assert!(lib_rest(&a_off).contains("codec"), "{}", lib_rest(&a_off));
}

/// Module `a` of the codec unit's program: a struct, a function that
/// builds one from a call with a spread (`expandSpreads` makes it a spread
/// helper past the slots, which stays in the unkept run of the functions
/// past the modules), and a body to edit.
const CODEC_A: &str = "pub struct Point:
  x: int
  y: int = 3

pub fn origin() -> Point:
  Point(x: 0)

pub fn moved() -> Point:
  Point(...origin(), x: 5)

pub fn small() -> int:
  1
";

/// The root module of the codec unit's program: a struct its one
/// `json.encode` call writes codecs for, after `a`'s slot. `tags` keeps
/// `Hen` off the flat entry (json_codec.lsc, `codecFlatDepth`: a list
/// member is not flat), so its entry calls its sure encoder and the
/// codecs' section holds more than one function: the check loop checks
/// its last function on its own (check_cache.lsc, `checkRuns`), and with
/// the entry alone in the section the unit would hold nothing. The flat
/// entry's own cache tests are `flat_codec_program`'s.
const CODEC_MAIN: &str = "import lsc/json
import a

struct Hen:
  name: str
  tags: List<int> = []
  eggs: int = 0

fn main[log]():
  r = json.encode<Hen>(Hen(name: \"ada\"))
  if r is str: log(r)
  log(a.moved().x)
  log(a.small())
";

fn codec_program(directory: &Path) {
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), CODEC_A).unwrap();
    std::fs::write(directory.join("main.lsc"), CODEC_MAIN).unwrap();
}

/// The codec unit's line (`check codec unit: <n> functions, nodes <from>
/// to <to>, ...`): its functions and its section's bounds.
fn codec_unit_line(output: &Output) -> Option<(usize, usize, usize)> {
    let err = text(&output.stderr);
    let rest = err.lines().find_map(|line| line.strip_prefix("lsc build: check codec unit: "))?;
    let words: Vec<&str> = rest.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    let functions = words.first()?.parse().ok()?;
    let at = words.iter().position(|w| *w == "nodes")?;
    Some((functions, words.get(at + 1)?.parse().ok()?, words.get(at + 3)?.parse().ok()?))
}

/// Whether the log says the codec unit was checked: missed, checked in
/// pieces, or checked with no key.
fn codecs_checked(output: &Output) -> bool {
    let err = text(&output.stderr);
    err.contains("lsc build: check miss the json codecs")
        || err.contains("lsc build: check pieces of the json codecs")
        || err.contains("lsc build: check fresh the json codecs")
}

/// Whether the log says the codec unit was read back.
fn codecs_hit(output: &Output) -> bool {
    text(&output.stderr).lines().any(|line| line.starts_with("lsc build: check hit the json codecs"))
}

/// The `way` build's executable is a build without the build cache's.
fn assert_same_executable(directory: &Path, way: &str) {
    let off = build_with(directory, "off", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    let got = std::fs::read(directory.join(format!("out-{way}/out"))).unwrap();
    let want = std::fs::read(directory.join("out-off/out")).unwrap();
    assert!(got == want, "the {way} build's executable differs from a build without the cache");
}

/// The codec unit misses cold,
/// hits warm, with every unit's end facts read back; it hits after a body
/// edit of the module that holds the spread helper, which misses alone, and
/// after a function added before the codecs; the helper is checked in the
/// unkept run of the functions past the modules, never as a codec; every
/// build passes `verify` and makes a build without the cache's executable.
#[test]
fn the_json_codecs_are_a_unit_of_their_own() {
    let directory = scratch("codec-unit");
    codec_program(&directory);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (functions, from, to) =
        codec_unit_line(&cold).unwrap_or_else(|| panic!("no codec unit line: {}", text(&cold.stderr)));
    assert!(functions > 0 && to > from, "{}", text(&cold.stderr));
    assert!(codecs_checked(&cold), "{}", text(&cold.stderr));
    assert!(
        text(&cold.stderr).contains("check fresh the functions past the modules"),
        "{}",
        text(&cold.stderr)
    );
    let warm = build_with(&directory, "codecv", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert!(codecs_hit(&warm), "{}", text(&warm.stderr));
    assert!(!text(&warm.stderr).contains("lsc build: check end-miss"), "{}", text(&warm.stderr));
    edit(&directory, "a/a.lsc", "  1\n", "  2\n");
    let body = build_with(&directory, "codecv", &[]);
    assert!(body.status.success(), "{}", text(&body.stderr));
    assert!(codecs_hit(&body), "{}", text(&body.stderr));
    assert!(logged(&body, "miss").iter().any(|m| m == "a"), "{}", text(&body.stderr));
    assert!(!logged(&body, "miss").iter().any(|m| m == "main.lsc"), "{}", text(&body.stderr));
    assert_same_executable(&directory, "codecv");
    // Criterion 4's second test: a function the codecs do not call, added
    // before them, leaves their content and their start as they were.
    edit(&directory, "a/a.lsc", "pub fn small", "pub fn added() -> int:\n  7\n\npub fn small");
    let added = build_with(&directory, "codecv", &[]);
    assert!(added.status.success(), "{}", text(&added.stderr));
    assert!(codecs_hit(&added), "{}", text(&added.stderr));
    assert_eq!(codec_unit_line(&added).map(|(_, f, _)| f), Some(from), "{}", text(&added.stderr));
}

/// Module `a` grows past its slot, so the
/// codecs start further on; their unit's key, from their start, is the
/// same, and it hits under `verify` at the new start.
#[test]
fn the_json_codecs_hit_where_their_start_moved() {
    let directory = scratch("codec-unit-moved");
    codec_program(&directory);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (_, from, _) = codec_unit_line(&cold).unwrap_or_else(|| panic!("{}", text(&cold.stderr)));
    let ones = vec!["1"; 3000].join(", ");
    edit(
        &directory,
        "a/a.lsc",
        "pub fn small",
        &format!("pub fn big() -> int:\n  xs = [{ones}]\n  xs.length()\n\npub fn small"),
    );
    let grown = build_with(&directory, "codecv", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    let (_, moved, _) = codec_unit_line(&grown).unwrap_or_else(|| panic!("{}", text(&grown.stderr)));
    assert!(moved > from, "the codecs did not move ({from} then, {moved} now): {}", text(&grown.stderr));
    assert!(codecs_hit(&grown), "{}", text(&grown.stderr));
    assert_same_executable(&directory, "codecv");
}

/// The codec unit's end facts are keyed and kept from the codecs' start
/// too: a module before the codecs that outgrows its slot moves the start,
/// and the unit's end facts still read back, the same under `verify` as
/// making them again.
#[test]
fn the_json_codecs_end_facts_hit_where_their_start_moved() {
    let directory = scratch("codec-unit-end-moved");
    codec_program(&directory);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (_, from, _) = codec_unit_line(&cold).unwrap_or_else(|| panic!("{}", text(&cold.stderr)));
    assert!(
        text(&cold.stderr).contains("check end-miss the json codecs"),
        "the cold build kept no codec end facts: {}",
        text(&cold.stderr)
    );
    let ones = vec!["1"; 3000].join(", ");
    edit(
        &directory,
        "a/a.lsc",
        "pub fn small",
        &format!("pub fn big() -> int:\n  xs = [{ones}]\n  xs.length()\n\npub fn small"),
    );
    let grown = build_with(&directory, "codecv", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    let (_, moved, _) = codec_unit_line(&grown).unwrap_or_else(|| panic!("{}", text(&grown.stderr)));
    assert!(moved > from, "the codecs did not move ({from} then, {moved} now): {}", text(&grown.stderr));
    assert!(codecs_hit(&grown), "{}", text(&grown.stderr));
    assert!(
        !text(&grown.stderr).contains("check end-miss the json codecs"),
        "the codec unit's end facts missed where its start moved: {}",
        text(&grown.stderr)
    );
    assert!(text(&grown.stderr).contains("check end facts: "), "{}", text(&grown.stderr));
    assert_same_executable(&directory, "codecv");
}

/// A field added to a struct a codec reads, and a
/// new `json.decode<T>` call, each miss the codec unit under `verify`; the
/// field, which grows the codecs within their padding, leaves the codecs'
/// section where it was, so no later section's ids move.
#[test]
fn a_codec_edit_misses_the_json_codecs() {
    let directory = scratch("codec-unit-miss");
    codec_program(&directory);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (_, from, to) = codec_unit_line(&cold).unwrap_or_else(|| panic!("{}", text(&cold.stderr)));
    edit(&directory, "main.lsc", "  eggs: int = 0\n", "  eggs: int = 0\n  legs: int = 2\n");
    let field = build_with(&directory, "codecv", &[]);
    assert!(field.status.success(), "{}", text(&field.stderr));
    assert!(codecs_checked(&field) && !codecs_hit(&field), "{}", text(&field.stderr));
    assert_eq!(codec_unit_line(&field).map(|(_, f, t)| (f, t)), Some((from, to)), "{}", text(&field.stderr));
    edit(
        &directory,
        "main.lsc",
        "  log(a.small())\n",
        "  log(a.small())\n  d = json.decode<Hen>(\"{}\")\n  if d is Hen: log(d.name)\n",
    );
    let decode = build_with(&directory, "codecv", &[]);
    assert!(decode.status.success(), "{}", text(&decode.stderr));
    assert!(codecs_checked(&decode) && !codecs_hit(&decode), "{}", text(&decode.stderr));
    assert_same_executable(&directory, "codecv");
}

/// The flat entry's program (json_codec.lsc, `codecFlatEntry`): `CODEC_A`,
/// and a root module whose `json.encode` calls are each of a flat struct,
/// so each entry is one interpolation with no sure encoder: `Hen` alone, or
/// `Hen` and `Pen`.
fn flat_codec_program(directory: &Path, pen: bool) {
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), CODEC_A).unwrap();
    let (pen_type, pen_call) = if pen {
        (
            "struct Pen:\n  label: str\n  open: bool = true\n\n",
            "  p = json.encode<Pen>(Pen(label: \"coop\"))\n  if p is str: log(p)\n",
        )
    } else {
        ("", "")
    };
    std::fs::write(
        directory.join("main.lsc"),
        format!(
            "import lsc/json\nimport a\n\nstruct Hen:\n  name: str\n  eggs: int = 0\n\n{pen_type}fn main[log]():\n  r = json.encode<Hen>(Hen(name: \"ada\"))\n  if r is str: log(r)\n{pen_call}  log(a.moved().x)\n  log(a.small())\n"
        ),
    )
    .unwrap();
}

/// A flat entry alone in the codecs' section is the check loop's last
/// function, which the loop checks on its own each build
/// (check_cache.lsc, `checkRuns`), so the program keeps no codec unit; its
/// builds still pass `verify` and make a build without the cache's
/// executable: cold, warm, after a field added to the flat struct (whose
/// module misses), after a body edit of `a`, and where `a` outgrows its
/// slot and the codecs' section moves.
#[test]
fn a_flat_encode_entry_alone_builds_as_without_the_cache() {
    let directory = scratch("codec-flat-alone");
    flat_codec_program(&directory, false);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert!(codec_unit_line(&cold).is_none(), "a lone flat entry made a codec unit: {}", text(&cold.stderr));
    assert_same_executable(&directory, "codecv");
    let warm = build_with(&directory, "codecv", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert!(!text(&warm.stderr).contains("lsc build: check end-miss"), "{}", text(&warm.stderr));
    assert_same_executable(&directory, "codecv");
    edit(&directory, "main.lsc", "  eggs: int = 0\n", "  eggs: int = 0\n  legs: int = 2\n");
    let field = build_with(&directory, "codecv", &[]);
    assert!(field.status.success(), "{}", text(&field.stderr));
    assert!(logged(&field, "miss").iter().any(|m| m == "main.lsc"), "{}", text(&field.stderr));
    assert_same_executable(&directory, "codecv");
    edit(&directory, "a/a.lsc", "  1\n", "  2\n");
    let body = build_with(&directory, "codecv", &[]);
    assert!(body.status.success(), "{}", text(&body.stderr));
    assert_same_executable(&directory, "codecv");
    let ones = vec!["1"; 3000].join(", ");
    edit(
        &directory,
        "a/a.lsc",
        "pub fn small",
        &format!("pub fn big() -> int:\n  xs = [{ones}]\n  xs.length()\n\npub fn small"),
    );
    let grown = build_with(&directory, "codecv", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    assert_same_executable(&directory, "codecv");
}

/// Flat entries in the codec unit: with two flat structs' entries in the
/// codecs' section, the unit holds the one the loop does not check last.
/// It misses cold and hits warm with its end facts read back; it hits
/// after a body edit of `a`; it hits where `a` outgrows its slot and its
/// start moves, its end facts too; and a field added to each flat struct
/// misses it. Every build passes `verify` and makes a build without the
/// cache's executable.
#[test]
fn flat_encode_entries_in_the_codec_unit_miss_on_a_field_and_hit_where_moved() {
    let directory = scratch("codec-flat-unit");
    flat_codec_program(&directory, true);
    let cold = build_with(&directory, "codecv", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    let (functions, from, to) =
        codec_unit_line(&cold).unwrap_or_else(|| panic!("no codec unit line: {}", text(&cold.stderr)));
    assert!(functions > 0 && to > from, "{}", text(&cold.stderr));
    assert!(codecs_checked(&cold), "{}", text(&cold.stderr));
    assert_same_executable(&directory, "codecv");
    let warm = build_with(&directory, "codecv", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert!(codecs_hit(&warm), "{}", text(&warm.stderr));
    assert!(!text(&warm.stderr).contains("lsc build: check end-miss"), "{}", text(&warm.stderr));
    assert_same_executable(&directory, "codecv");
    edit(&directory, "a/a.lsc", "  1\n", "  2\n");
    let body = build_with(&directory, "codecv", &[]);
    assert!(body.status.success(), "{}", text(&body.stderr));
    assert!(codecs_hit(&body), "{}", text(&body.stderr));
    assert_same_executable(&directory, "codecv");
    let ones = vec!["1"; 3000].join(", ");
    edit(
        &directory,
        "a/a.lsc",
        "pub fn small",
        &format!("pub fn big() -> int:\n  xs = [{ones}]\n  xs.length()\n\npub fn small"),
    );
    let grown = build_with(&directory, "codecv", &[]);
    assert!(grown.status.success(), "{}", text(&grown.stderr));
    let (_, moved, _) = codec_unit_line(&grown).unwrap_or_else(|| panic!("{}", text(&grown.stderr)));
    assert!(moved > from, "the codecs did not move ({from} then, {moved} now): {}", text(&grown.stderr));
    assert!(codecs_hit(&grown), "{}", text(&grown.stderr));
    assert!(
        !text(&grown.stderr).contains("check end-miss the json codecs"),
        "the codec unit's end facts missed where its start moved: {}",
        text(&grown.stderr)
    );
    assert_same_executable(&directory, "codecv");
    edit(&directory, "main.lsc", "  eggs: int = 0\n", "  eggs: int = 0\n  legs: int = 2\n");
    edit(&directory, "main.lsc", "  open: bool = true\n", "  open: bool = true\n  size: int = 1\n");
    let field = build_with(&directory, "codecv", &[]);
    assert!(field.status.success(), "{}", text(&field.stderr));
    assert!(codecs_checked(&field) && !codecs_hit(&field), "{}", text(&field.stderr));
    assert_same_executable(&directory, "codecv");
}

/// The codec unit's kill switch and a program with no codecs: `off` checks the
/// functions past the modules in one unkept run, as before, and passes
/// `verify`; a program with no codecs has no codec unit, no key and no
/// entry of one.
#[test]
fn the_codec_unit_switched_off_and_a_program_with_none() {
    let directory = scratch("codec-unit-off");
    codec_program(&directory);
    let off = build_with(&directory, "codecoff", &[]);
    assert!(off.status.success(), "{}", text(&off.stderr));
    assert!(codec_unit_line(&off).is_none(), "{}", text(&off.stderr));
    assert!(text(&off.stderr).contains("the functions past the modules"), "{}", text(&off.stderr));
    let again = build_with(&directory, "codecoff", &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(!codecs_hit(&again), "{}", text(&again.stderr));
    let plain = scratch("codec-unit-none");
    program(&plain);
    let none = build_with(&plain, "codecv", &[]);
    assert!(none.status.success(), "{}", text(&none.stderr));
    assert!(codec_unit_line(&none).is_none(), "{}", text(&none.stderr));
    assert!(!text(&none.stderr).contains("the json codecs"), "{}", text(&none.stderr));
}

/// The tripwire of the codec unit's stand-aside under `LSC_MODULE_KEYS`:
/// with the module keys at lsc's own default, the codec unit is on. A
/// change that makes `verify` or `on` the default, in CI or anywhere,
/// fails this test until the codec unit's content holds the free
/// functions' waiting bits, so the unit does not go off unseen with it.
#[test]
fn the_codec_unit_is_on_under_the_default_module_keys() {
    let directory = scratch("codec-unit-default-keys");
    codec_program(&directory);
    let cold = build_with(&directory, "codecdefault", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert!(
        codec_unit_line(&cold).is_some(),
        "the module keys' default turned the codec unit off: hold the waiting bits in its content first: {}",
        text(&cold.stderr)
    );
}

/// Under `LSC_MODULE_KEYS` other than `off` (`verify` and `on`), the codec unit
/// stays on: `checkCodecParts` folds the codecs' own methods digest and waiting
/// bits into its module-key content, so the codec unit hits on warm builds and
/// passes both `LSC_CHECK_CACHE=verify` and `LSC_MODULE_KEYS=verify`.
#[test]
fn the_codec_unit_is_on_under_module_keys() {
    let directory = scratch("codec-unit-module-keys");
    codec_program(&directory);
    let cold = build_with(&directory, "codecmk", &[]);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert!(codec_unit_line(&cold).is_some(), "{}", text(&cold.stderr));
    assert!(codecs_checked(&cold), "{}", text(&cold.stderr));
    edit(&directory, "a/a.lsc", "pub fn small() -> int:\n  1", "pub fn small() -> int:\n  2");
    let warm = build_with(&directory, "codecmk", &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert!(codec_unit_line(&warm).is_some(), "{}", text(&warm.stderr));
    assert!(codecs_hit(&warm), "{}", text(&warm.stderr));
    assert_same_executable(&directory, "codecmk");

    // Also verify explicit `LSC_MODULE_KEYS=on` hits the codec unit and matches cold bytes.
    let dir_on = scratch("codec-unit-module-keys-on");
    codec_program(&dir_on);
    let cold_on = build_with(&dir_on, "codecmkon", &[]);
    assert!(cold_on.status.success(), "{}", text(&cold_on.stderr));
    assert!(codec_unit_line(&cold_on).is_some(), "{}", text(&cold_on.stderr));
    edit(&dir_on, "a/a.lsc", "pub fn small() -> int:\n  1", "pub fn small() -> int:\n  2");
    let warm_on = build_with(&dir_on, "codecmkon", &[]);
    assert!(warm_on.status.success(), "{}", text(&warm_on.stderr));
    assert!(codecs_hit(&warm_on), "{}", text(&warm_on.stderr));
    assert_same_executable(&dir_on, "codecmkon");
}

// The check's module keys (check_module_keys.lsc; `LSC_MODULE_KEYS`, the
// switch lightscript/module-keys). The check takes main.lsc's run first,
// then `low`, `mid`, `far` and `zed`, in import order. `low` and `mid`
// name no function that comes to wait; `far` takes a function value, so
// its group keys every free function's waiting bit (the function-value
// fallback); `zed`, checked last, holds `parse`, which `MK_PARSE_WAITS`
// makes wait, as step 0's kind 4 made a parse function wait.
const MK_LOW: &str = "pub struct Box:
  n: int

pub fn boxed(n: int) -> Box:
  Box(n: n)

pub fn opened(b: Box) -> int:
  b.n
";

const MK_MID: &str = "import low

pub fn relay() -> int:
  low.opened(low.boxed(4))
";

const MK_FAR: &str = "pub fn apply(x: int, f: (int) -> int) -> int:
  f(x)

pub fn label() -> str:
  \"far\"
";

const MK_ZED: &str = "fn parse(text: str) -> int:
  text.length()

pub fn fetch() -> int:
  ch = Channel<int>(capacity: 1)
  _ <= ch.send(1)
  _ <= ch.receive()
  parse(\"abc\")
";

const MK_MAIN: &str = "import low
import mid
import far
import zed

fn main[log]():
  n <= zed.fetch()
  log(n.text())
  log(mid.relay().text())
  m = far.apply(2): x => x.add(1, saturate)
  log(m.text())
  log(far.label())
";

/// `parse` made to wait, and its call in `fetch` waited.
const MK_PARSE_WAITS: [(&str, &str); 2] = [
    (
        "fn parse(text: str) -> int:\n  text.length()\n",
        "fn parse(text: str) -> int:\n  ch = Channel<int>(capacity: 1)\n  _ <= ch.send(1)\n  _ <= ch.receive()\n  text.length()\n",
    ),
    ("  parse(\"abc\")\n", "  n <= parse(\"abc\")\n  n\n"),
];

fn mk_program(directory: &Path) {
    for (module, source) in [("low", MK_LOW), ("mid", MK_MID), ("far", MK_FAR), ("zed", MK_ZED)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), source).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), MK_MAIN).unwrap();
}

/// The same program with a module `aaa` before the others, so each of
/// theirs sits at other node ids and lines in the joined program.
fn mk_program_shifted(directory: &Path) {
    mk_program(directory);
    std::fs::create_dir_all(directory.join("aaa")).unwrap();
    std::fs::write(
        directory.join("aaa/aaa.lsc"),
        "pub fn extra() -> str:\n  let out = \"extra\"\n  for x in [1, 2, 3]:\n    now out = out + x.text()\n  out\n",
    )
    .unwrap();
    let main = MK_MAIN.replacen("import low\n", "import aaa\nimport low\n", 1).replacen(
        "fn main[log]():\n",
        "fn main[log]():\n  log(aaa.extra())\n",
        1,
    );
    std::fs::write(directory.join("main.lsc"), main).unwrap();
}

fn mk_edit_waits(directory: &Path) {
    for (from, to) in MK_PARSE_WAITS {
        edit(directory, "zed/zed.lsc", from, to);
    }
}

/// A build of `directory` into `out-mk/out`, in `cache`, with `vars` set
/// over the check switches' defaults (relocation on, as these tests check
/// it), outside a CI unless `vars` say otherwise.
fn mk_build(directory: &Path, cache: &Path, vars: &[(&str, &str)]) -> Output {
    std::fs::create_dir_all(directory.join("out-mk")).unwrap();
    let mut command = lsc_command();
    command
        .current_dir(directory)
        .env("LSC_CHECK_RELOCATE", "on")
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("CI", "false")
        .env("LSC_CI_RUN_KIND", "")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_END_PACK")
        .env_remove("LSC_CHECK_JOBS")
        .env_remove("LSC_CHECK_ACROSS")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_MODULE_KEYS")
        .args(["build", "main.lsc", "-o", "out-mk/out"]);
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(&mut command)
}

/// The lines of a build's log after `lsc build: <prefix>`.
fn mk_lines(output: &Output, prefix: &str) -> Vec<String> {
    let full = format!("lsc build: {prefix}");
    text(&output.stderr).lines().filter_map(|line| line.strip_prefix(&full)).map(str::to_string).collect()
}

/// The `check module keys verify: ...` summary line of a build, after its
/// prefix.
fn mk_verify_line(output: &Output) -> Option<String> {
    mk_lines(output, "check module keys verify: ").into_iter().find(|l| l.contains("new-key-only"))
}

/// The `check D <hex>` digest a build's log names.
fn mk_d(output: &Output) -> String {
    mk_lines(output, "check D ").first().and_then(|l| l.split(':').next()).unwrap_or_default().to_string()
}

/// The module keys' D a build's log names (`check module keys <mode>: D <hex>, ...`).
fn mk_module_d(output: &Output) -> String {
    mk_lines(output, "check module keys ")
        .iter()
        .find_map(|l| l.split(": D ").nth(1).map(|r| r.split(',').next().unwrap_or("").to_string()))
        .unwrap_or_default()
}

/// The modules a build's log names as `check miss <module>[ group <n>]`,
/// by module.
fn mk_missed(output: &Output) -> Vec<String> {
    let mut out: Vec<String> = mk_lines(output, "check miss ")
        .iter()
        .map(|l| l.split(" group ").next().unwrap_or("").to_string())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A free function made to wait (kind 4) moves D(first) today, so every
/// run misses; under `LSC_MODULE_KEYS=on` it moves neither the module keys'
/// D nor the keys of `low` and `mid`, whose groups name no function that
/// came to wait, nor main.lsc's: only `zed`, which holds it, and `far`,
/// which takes a function value (the fallback), miss; and the build gives
/// the bytes a build without the cache gives.
#[test]
fn a_free_function_made_to_wait_moves_only_the_check_groups_that_name_it() {
    let off_dir = scratch("mk-kind4-off");
    mk_program(&off_dir);
    let off_cache = off_dir.join("cache");
    let off_vars = [("LSC_MODULE_KEYS", "off")];
    let before = mk_build(&off_dir, &off_cache, &off_vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    mk_edit_waits(&off_dir);
    let after = mk_build(&off_dir, &off_cache, &off_vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_ne!(mk_d(&before), mk_d(&after), "today's D holds every waiting function");

    let on_dir = scratch("mk-kind4-on");
    mk_program(&on_dir);
    let on_cache = on_dir.join("cache");
    let on_vars = [("LSC_MODULE_KEYS", "on")];
    let cold = mk_build(&on_dir, &on_cache, &on_vars);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    assert!(text(&cold.stderr).contains("function-value fallbacks"), "{}", text(&cold.stderr));
    mk_edit_waits(&on_dir);
    let warm = mk_build(&on_dir, &on_cache, &on_vars);
    let err = text(&warm.stderr);
    assert!(warm.status.success(), "{err}");
    assert_eq!(mk_module_d(&cold), mk_module_d(&warm), "the module keys' D moved: {err}");
    let missed = mk_missed(&warm);
    assert_eq!(missed, ["far", "zed"], "{err}");
    // Their end facts and uses verdicts are kept too.
    let end_missed = mk_lines(&warm, "check end-miss ");
    assert!(!end_missed.iter().any(|m| m == "low" || m == "mid" || m == "main.lsc"), "{end_missed:?}: {err}");
    let kept_uses: usize =
        uses_said(&warm).split(' ').next().unwrap().parse().unwrap_or_else(|_| panic!("{err}"));
    assert!(kept_uses >= 2, "{}", uses_said(&warm));
    let kept_bytes = std::fs::read(on_dir.join("out-mk/out")).unwrap();
    let fresh = mk_build(&on_dir, &on_dir.join("cache-none"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(fresh.status.success(), "{}", text(&fresh.stderr));
    let fresh_bytes = std::fs::read(on_dir.join("out-mk/out")).unwrap();
    assert!(kept_bytes == fresh_bytes, "LSC_MODULE_KEYS=on gave other bytes than a build without the cache");
}

/// The function-value fallback: `far`, which takes a `(int) -> int`, keys
/// every free function's waiting bit (`check module key part far ...
/// waits all <hex>`), which moves when `parse` comes to wait; `mid`'s
/// part, its own names' bits, does not. The count is logged.
#[test]
fn a_group_that_takes_a_function_value_keys_every_waiting_bit() {
    let directory = scratch("mk-fallback");
    mk_program(&directory);
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on"), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
    let before = mk_build(&directory, &cache, &vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    let part = |output: &Output, module: &str| -> String {
        let prefix = format!("{module} group 0 waits ");
        mk_lines(output, "check module key part ")
            .iter()
            .find_map(|l| l.strip_prefix(&prefix).map(str::to_string))
            .unwrap_or_else(|| panic!("no waits part of {module}: {}", text(&output.stderr)))
    };
    assert!(part(&before, "far").starts_with("all "), "{}", part(&before, "far"));
    assert!(!part(&before, "mid").starts_with("all "), "{}", part(&before, "mid"));
    let fallbacks = mk_lines(&before, "check module keys on: ");
    assert!(fallbacks.iter().any(|l| !l.contains(" 0 function-value fallbacks")), "{fallbacks:?}");
    mk_edit_waits(&directory);
    let after = mk_build(&directory, &cache, &vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_ne!(part(&before, "far"), part(&after, "far"));
    assert_eq!(part(&before, "mid"), part(&after, "mid"));
}

/// Every new key part holds no position: `low`'s, `mid`'s and `far`'s
/// waits parts are the same in a program where another
/// module sits before them, under `on` and `verify`.
#[test]
fn the_check_module_key_parts_are_the_same_where_a_module_sits_elsewhere() {
    for mode in ["on", "verify"] {
        let vars = [("LSC_MODULE_KEYS", mode), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
        let plain = scratch(&format!("mk-place-{mode}"));
        mk_program(&plain);
        let shifted = scratch(&format!("mk-place-shifted-{mode}"));
        mk_program_shifted(&shifted);
        let a = mk_build(&plain, &plain.join("cache"), &vars);
        let b = mk_build(&shifted, &shifted.join("cache"), &vars);
        assert!(a.status.success(), "{}", text(&a.stderr));
        assert!(b.status.success(), "{}", text(&b.stderr));
        let parts = |output: &Output| -> Vec<String> {
            let mut out: Vec<String> = mk_lines(output, "check module key part ")
                .into_iter()
                .filter(|l| l.starts_with("low ") || l.starts_with("mid ") || l.starts_with("far "))
                // The unchained keys, and the uses keys made of them, hold
                // the module keys' D(first), which is the program's: their
                // own place tests are below.
                .filter(|l| !l.contains(" unchained ") && !l.contains(" uses "))
                .collect();
            out.sort();
            out
        };
        let (pa, pb) = (parts(&a), parts(&b));
        assert!(pa.iter().any(|l| l.contains(" waits ")), "{mode}: no waits part: {}", text(&a.stderr));
        assert_eq!(pa, pb, "{mode}: a part moved with its module's place");
    }
}

/// Under `verify`, today's keys decide and the module keys are checked
/// beside them: after `parse` comes to wait, `low`'s and `mid`'s runs,
/// end facts and uses verdicts are new-key-only hits, each compared with
/// what this check made, with no difference.
#[test]
fn verify_compares_the_check_module_keys_new_key_only_hits() {
    let directory = scratch("mk-verify");
    mk_program(&directory);
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "verify")];
    let first = mk_build(&directory, &cache, &vars);
    assert!(first.status.success(), "{}", text(&first.stderr));
    mk_edit_waits(&directory);
    let second = mk_build(&directory, &cache, &vars);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let said = mk_verify_line(&second);
    let line = said.unwrap_or_else(|| panic!("no verify line: {err}"));
    let hits: usize = line.split(' ').next().unwrap().parse().unwrap();
    assert!(hits >= 2, "{line}");
    assert!(line.contains(&format!("{hits} new-key-only hits ({hits} compared), 0 differences")), "{line}");
    // Today's key decided: D moved, so no run's own key hit.
    assert_ne!(mk_d(&first), mk_d(&second), "{err}");
}

/// Under `verify` in a CI, a new-key-only hit found to differ fails the
/// check: a run's (`LSC_TEST_CHECK_VERIFY=module-run:mid`), its end facts'
/// (`module-end:mid`), its uses verdict's (`module-uses:mid`) and its
/// unchained key read from the pack (`unchained-pack:mid`). (Outside
/// a CI and our runners a difference is counted and the build goes on; the
/// runners this suite runs on fail as CI does, `fixInCi`.)
#[test]
fn a_check_module_key_difference_fails_the_check_in_ci() {
    for hook in ["module-run:mid", "module-end:mid", "module-uses:mid", "unchained-pack:mid"] {
        let directory = scratch(&format!("mk-differ-{}", hook.replace(':', "-")));
        mk_program(&directory);
        let cache = directory.join("cache");
        let first = mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify"), ("CI", "1")]);
        assert!(first.status.success(), "{hook}: {}", text(&first.stderr));
        if hook.starts_with("unchained-pack:") {
            // A body edit in `zed`, checked last: `mid`'s run hits its entry
            // and takes its unchained key from the pack.
            edit(&directory, "zed/zed.lsc", "  parse(\"abc\")\n", "  parse(\"abcd\")\n");
        } else {
            mk_edit_waits(&directory);
        }
        let failed = mk_build(
            &directory,
            &cache,
            &[("LSC_MODULE_KEYS", "verify"), ("CI", "1"), ("LSC_TEST_CHECK_VERIFY", hook)],
        );
        let err = text(&failed.stderr);
        assert!(!failed.status.success(), "{hook}: a difference passed in CI: {err}");
        assert!(err.contains("lsc's check module keys kept another result"), "{hook}: {err}");
    }
}

/// Kind 5: a body edit that interns a new type in one module moved every
/// module's uses key today (the env's digest), so the same edit under
/// `off` keeps fewer records than `on`; under `on` each module's uses key
/// is made of its runs' unchained keys, which the edit in `far` does not
/// move for the others, so they keep theirs. The edit's tuple
/// type, `(int, str, bool, float64)`, is interned nowhere else.
#[test]
fn a_new_type_in_one_module_keeps_the_others_uses_verdicts_by_module() {
    let mut kept_by_mode = Vec::new();
    for mode in ["off", "on"] {
        let directory = scratch(&format!("mk-kind5-{mode}"));
        mk_program(&directory);
        let cache = directory.join("cache");
        let vars = [("LSC_MODULE_KEYS", mode)];
        let first = mk_build(&directory, &cache, &vars);
        assert!(first.status.success(), "{mode}: {}", text(&first.stderr));
        let modules: usize =
            uses_said(&first).split(" of ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        edit(
            &directory,
            "far/far.lsc",
            "  \"far\"\n",
            "  (_, named, _, _) = (1, \"far\", true, 2.5)\n  named\n",
        );
        let second = mk_build(&directory, &cache, &vars);
        assert!(second.status.success(), "{mode}: {}", text(&second.stderr));
        let kept: usize = uses_said(&second).split(' ').next().unwrap().parse().unwrap();
        kept_by_mode.push((mode, kept, modules, uses_said(&second)));
    }
    let (_, off_kept, _, off_said) = &kept_by_mode[0];
    let (_, on_kept, modules, on_said) = &kept_by_mode[1];
    assert!(on_kept + 2 >= *modules, "on: {on_said}");
    assert!(
        off_kept < on_kept,
        "off kept as many as on, so the edit moved nothing on: off {off_said}, on {on_said}"
    );
}

/// The modules' lines `modules at <bases>, lines ...` of a build's log.
fn mk_bases(output: &Output) -> String {
    mk_lines(output, "modules at ").first().cloned().unwrap_or_default()
}

/// Each run's unchained key (`check module key part <module> run <n>
/// unchained <hex>`) holds no place: main.lsc, checked first, grown past
/// its slot moves every later module's node ids, and `low`'s, `mid`'s and
/// `far`'s and `zed`'s unchained keys stay the same, `zed` holding a closure
/// literal with no expected type.
#[test]
fn the_unchained_run_keys_are_the_same_where_a_modules_ids_moved() {
    let directory = scratch("mk-unchained-place");
    mk_program(&directory);
    // A closure literal with no expected type, typed `closure<id>` from
    // its node until its call: its text is written by its place.
    edit(
        &directory,
        "zed/zed.lsc",
        "pub fn fetch() -> int:\n",
        "pub fn literal() -> int:\n  g = x => x\n  g(3)\n\npub fn fetch() -> int:\n",
    );
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on"), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
    let before = mk_build(&directory, &cache, &vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    // Each `log("...")` line is 2 nodes (the call and its string), and
    // main.lsc leaves its 2048-id slot past 1920 nodes (`moduleSlot`), so
    // 1200 lines outgrow it; its lines stay in their 2048-line slot.
    let grown: String = (0..1200).map(|i| format!("  log(\"grown {i}\")\n")).collect();
    edit(&directory, "main.lsc", "fn main[log]():\n", &format!("fn main[log]():\n{grown}"));
    let after = mk_build(&directory, &cache, &vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_ne!(mk_bases(&before), mk_bases(&after), "main.lsc did not outgrow its slot");
    let unchained = |output: &Output| -> Vec<String> {
        let mut out: Vec<String> = mk_lines(output, "check module key part ")
            .into_iter()
            .filter(|l| l.contains(" unchained "))
            .filter(|l| {
                l.starts_with("low ")
                    || l.starts_with("mid ")
                    || l.starts_with("far ")
                    || l.starts_with("zed ")
            })
            .collect();
        out.sort();
        out
    };
    assert!(!unchained(&before).is_empty(), "{}", text(&before.stderr));
    assert_eq!(unchained(&before), unchained(&after));
}

/// An edit that changes what one module's run gives the runs after it (a
/// new type interned in `low`) moves every later run's chained key, so
/// today every later module's end facts and uses verdicts are made again;
/// under `LSC_MODULE_KEYS=on` they are keyed by each run's unchained key
/// (`checkUnchainedRunKey`), and only `low`'s are.
#[test]
fn a_changed_run_keeps_the_end_and_uses_records_of_the_modules_after_it() {
    let edit_low = |directory: &Path| {
        edit(directory, "low/low.lsc", "  b.n\n", "  (_, n, _) = (1, b.n, true)\n  n\n");
    };
    let mut ended = Vec::new();
    for mode in ["off", "on"] {
        let directory = scratch(&format!("mk-ripple-{mode}"));
        mk_program(&directory);
        let cache = directory.join("cache");
        let vars = [("LSC_MODULE_KEYS", mode)];
        let first = mk_build(&directory, &cache, &vars);
        assert!(first.status.success(), "{mode}: {}", text(&first.stderr));
        edit_low(&directory);
        let second = mk_build(&directory, &cache, &vars);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{mode}: {err}");
        let mut end_missed = mk_lines(&second, "check end-miss ");
        end_missed.sort();
        let kept: usize = uses_said(&second).split(' ').next().unwrap().parse().unwrap();
        ended.push((mode, end_missed, kept, err));
    }
    let (_, off_missed, _, off_err) = &ended[0];
    assert!(off_missed.iter().any(|m| m == "zed"), "today the chain ripples to zed: {off_err}");
    let (_, on_missed, on_kept, on_err) = &ended[1];
    assert_eq!(on_missed, &["low"], "{on_err}");
    let modules: usize = on_err
        .lines()
        .find_map(|l| l.strip_prefix("lsc build: check uses: "))
        .and_then(|r| r.split(" of ").nth(1))
        .and_then(|r| r.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    assert!(*on_kept + 1 >= modules, "{on_kept} of {modules}: {on_err}");
}

// The key inputs' classification: every input the digests below write is classified, so an
// input added to one later is a choice someone made, not a key that
// silently reads a program-wide or body-derived fact.

/// What a key input is, for a per-module key: the module's own text and
/// nodes and what its own check or lowering made of them (`Own`); what it
/// reads of other modules' declarations and signatures (`Interface`); a
/// fact other functions' bodies decide, such as whether a callee waits or
/// owns its arguments (`Callee`); or a whole-program state or switch
/// (`Flag`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum KeyInput {
    Own,
    Interface,
    Callee,
    Flag,
}
use KeyInput::{Callee, Flag, Interface, Own};

/// Each digest function, by its compiler/lsc file and its header's start,
/// with every field of its parameters it reads (`key_inputs_read`) and how
/// each is classified (`KeyInput`): lowering's G, a run's head, its own
/// and outer parts, its module key; and check's D(first), run and job
/// keys, group contents, end facts' and uses verdicts' keys, and the
/// module keys'.
/// A digest function's file, its header's start and its inputs' rows.
type KeyFunction = (&'static str, &'static str, &'static [(&'static str, KeyInput)]);

const KEY_INPUTS: &[KeyFunction] = &[
    // lowering G: whole-program; its callee facts are the bodies' (waits, owns, takes).
    (
        "lower_cache.lsc",
        "fn globalDigest(",
        &[
            ("facts.env", Flag),
            ("facts.kernels", Flag),
            ("facts.sigs", Interface),
            ("l.budgets", Flag),
            ("l.carried", Flag),
            ("l.carries", Flag),
            ("l.data", Flag),
            ("l.exports", Flag),
            ("l.frees", Callee),
            ("l.functions", Flag),
            ("l.helpers", Flag),
            ("l.holds", Callee),
            ("l.labels", Flag),
            ("l.made", Flag),
            ("l.named", Flag),
            ("l.owns", Callee),
            ("l.params", Flag),
            ("l.passed", Callee),
            ("l.returns", Flag),
            ("l.suspended", Callee),
            ("l.takes", Callee),
            ("l.target", Flag),
            ("l.tasked", Callee),
            ("l.threads", Flag),
            ("l.tls", Flag),
            ("l.traces", Flag),
            ("l.waiting", Callee),
            ("l.whole", Flag),
            ("names.on", Flag),
            ("part.end", Flag),
            ("part.first", Flag),
            ("part.kind", Flag),
            ("program.fix", Flag),
            ("program.fix_bridge", Flag),
            ("program.funcs", Flag),
            ("program.launch_grants", Flag),
            ("program.nodes", Flag),
            ("program.prod", Flag),
            ("program.reach_dropped", Flag),
            ("program.runtime_unit", Flag),
            ("spans.end", Flag),
        ],
    ),
    // lowering G's parts.
    ("lower_cache.lsc", "fn globalParts(", &[("spans.end", Flag)]),
    // a lowering run's head (its local digest L(M)).
    (
        "lower_cache.lsc",
        "fn localDigest(",
        &[
            ("facts.kernels", Interface),
            ("facts.services", Interface),
            ("l.bodies", Own),
            ("l.checked", Own),
            ("l.traces", Own),
            ("names.ambiguous", Flag),
            ("names.on", Flag),
            ("program.funcs", Own),
            ("program.linked_nodes", Own),
            ("run.end", Own),
            ("run.first", Own),
            ("run.module", Own),
            ("run.nodes", Own),
            ("run.nodes_end", Own),
        ],
    ),
    // a lowering run's head: each of its functions.
    (
        "lower_cache.lsc",
        "fn digFunc(",
        &[
            ("f.body", Own),
            ("f.col", Own),
            ("f.line", Own),
            ("f.log", Own),
            ("f.name", Own),
            ("f.node", Own),
            ("f.params", Own),
            ("f.ret", Own),
            ("f.ret_node", Own),
            ("np.on", Flag),
        ],
    ),
    // a lowering run's head: each node's facts.
    (
        "lower_cache.lsc",
        "fn digNodeFacts(",
        &[
            ("facts.assignment_roots", Own),
            ("facts.block_params", Own),
            ("facts.capability_checks", Own),
            ("facts.capability_masks", Own),
            ("facts.capability_passes", Own),
            ("facts.capability_sources", Own),
            ("facts.closures", Own),
            ("facts.conforming", Own),
            ("facts.declared", Own),
            ("facts.inline_args", Own),
            ("facts.methods", Own),
            ("facts.narrowing_ids", Own),
            ("facts.optional", Own),
            ("facts.overflow_traps", Own),
            ("facts.region_caps", Own),
            ("facts.tests", Own),
            ("facts.types", Own),
            ("facts.wait_handles", Own),
            ("l.checked", Own),
            ("l.parents", Own),
            ("l.strings", Own),
            ("l.traces", Own),
            ("l.waiting", Callee),
            ("n.kind", Own),
            ("program.more", Own),
            ("program.names", Own),
            ("type_names.on", Flag),
        ],
    ),
    // a lowering run's head: its nodes.
    (
        "lower_cache.lsc",
        "fn digNodesFacts(",
        &[
            ("l.parents", Own),
            ("l.traces", Own),
            ("names.ambiguous", Flag),
            ("names.on", Flag),
            ("np.base", Flag),
            ("np.on", Flag),
            ("program.nodes", Own),
        ],
    ),
    // fn moduleRunKey(: reads no field of its parameters.
    ("lower_cache.lsc", "fn moduleRunKey(", &[]),
    // a lowering run's module key: what it reads of what left G.
    ("lower_cache.lsc", "fn waitsPart(", &[("l.functions", Callee), ("l.waiting", Callee)]),
    // a lowering run's module key: its wait reads by name.
    ("lower_cache.lsc", "fn digWaitReads(", &[("l.waiting", Callee)]),
    // a lowering run's head: the built-in names it reaches.
    ("lower_cache.lsc", "fn digBuiltNames(", &[("facts.env", Interface), ("l.functions", Interface)]),
    // a lowering run's head: the closures it reaches.
    (
        "lower_cache.lsc",
        "fn digReachedClosures(",
        &[
            ("facts.closures", Own),
            ("facts.copied_closures", Own),
            ("facts.env", Interface),
            ("l.waiting", Callee),
            ("names.on", Flag),
        ],
    ),
    // a lowering run's head: a service it holds.
    (
        "lower_cache.lsc",
        "fn digService(",
        &[
            ("names.on", Flag),
            ("s.bytes", Own),
            ("s.constructor", Own),
            ("s.fields", Own),
            ("s.node", Own),
            ("s.offsets", Own),
            ("s.types", Own),
        ],
    ),
    // a lowering run's own part: each node in its slot.
    (
        "lower_key_memo.lsc",
        "fn digOwnNode(",
        &[
            ("facts.assignment_roots", Own),
            ("facts.block_params", Own),
            ("facts.capability_checks", Own),
            ("facts.capability_masks", Own),
            ("facts.capability_passes", Own),
            ("facts.capability_sources", Own),
            ("facts.closures", Own),
            ("facts.conforming", Own),
            ("facts.declared", Own),
            ("facts.inline_args", Own),
            ("facts.methods", Own),
            ("facts.narrowing_ids", Own),
            ("facts.optional", Own),
            ("facts.overflow_traps", Own),
            ("facts.region_caps", Own),
            ("facts.tests", Own),
            ("facts.types", Own),
            ("facts.wait_handles", Own),
            ("l.checked", Own),
            ("l.parents", Own),
            ("l.strings", Own),
            ("l.traces", Own),
            ("l.waiting", Callee),
            ("n.col", Own),
            ("n.data", Own),
            ("n.kids", Own),
            ("n.kind", Own),
            ("n.line", Own),
            ("n.text", Own),
            ("n.value", Own),
            ("np.base", Own),
            ("program.more", Own),
            ("program.names", Own),
        ],
    ),
    // a lowering run's own part.
    (
        "lower_key_memo.lsc",
        "fn digOwnNodes(",
        &[("l.parents", Own), ("l.traces", Own), ("np.base", Own), ("program.nodes", Own)],
    ),
    // a lowering run's outer part: what it reaches outside its slot.
    (
        "lower_key_memo.lsc",
        "fn digOuter(",
        &[
            ("l.checked", Callee),
            ("l.parents", Callee),
            ("l.strings", Callee),
            ("l.traces", Callee),
            ("np.base", Own),
            ("program.nodes", Callee),
        ],
    ),
    // a lowering run's own and outer parts, joined.
    ("lower_key_memo.lsc", "fn reachKey[", &[("names.on", Flag)]),
    // check D(first)'s typer part: the whole program's start state.
    (
        "check_state.lsc",
        "fn csPutTyperWith(",
        &[
            ("t.accessors", Flag),
            ("t.affine_substitution", Flag),
            ("t.all_calls", Flag),
            ("t.allowed_walrus", Flag),
            ("t.assignment_roots", Flag),
            ("t.await_bubbles", Flag),
            ("t.bindings", Flag),
            ("t.block_params", Flag),
            ("t.block_scopes", Flag),
            ("t.body_waits", Callee),
            ("t.builtin_names", Flag),
            ("t.call_permits", Flag),
            ("t.calls", Flag),
            ("t.capabilities", Flag),
            ("t.capability_checks", Flag),
            ("t.capability_masks", Flag),
            ("t.capability_passes", Flag),
            ("t.capability_sources", Flag),
            ("t.case_types", Flag),
            ("t.case_values", Flag),
            ("t.closure_captures", Flag),
            ("t.closure_definitions", Flag),
            ("t.closure_depth", Flag),
            ("t.closure_locals", Flag),
            ("t.closure_params", Flag),
            ("t.closure_returns", Flag),
            ("t.closure_task_captures", Flag),
            ("t.closure_waits", Flag),
            ("t.closures", Flag),
            ("t.cond_depth", Flag),
            ("t.dead_narrowed", Flag),
            ("t.dead_tests", Flag),
            ("t.deferred_wait_errors", Flag),
            ("t.depth", Flag),
            ("t.detached_processes", Flag),
            ("t.detached_starts", Flag),
            ("t.discard_stmt", Flag),
            ("t.discard_tail", Flag),
            ("t.dispatch_sites", Flag),
            ("t.dispatches", Flag),
            ("t.each_statement", Flag),
            ("t.elif_if", Flag),
            ("t.elif_tested", Flag),
            ("t.explicit_capabilities", Flag),
            ("t.fallback_hints", Flag),
            ("t.flow", Flag),
            ("t.frame_locals", Flag),
            ("t.frame_tail", Flag),
            ("t.function_calls", Flag),
            ("t.function_name", Flag),
            ("t.generic_calls", Flag),
            ("t.generic_changes", Flag),
            ("t.generic_tests", Flag),
            ("t.gpu", Flag),
            ("t.gpu_methods", Flag),
            ("t.head_bindings", Flag),
            ("t.head_spine", Flag),
            ("t.held_used", Flag),
            ("t.held_via", Flag),
            ("t.in_test", Flag),
            ("t.int_methods", Flag),
            ("t.kept_errors", Flag),
            ("t.kept_reads", Flag),
            ("t.key_requirements", Flag),
            ("t.labels_matched", Flag),
            ("t.layers", Flag),
            ("t.limits", Flag),
            ("t.lint_capabilities", Flag),
            ("t.live_tests", Flag),
            ("t.locals", Flag),
            ("t.loop_tests", Flag),
            ("t.loops", Flag),
            ("t.main_tail", Flag),
            ("t.map_requirements", Flag),
            ("t.marked_method", Flag),
            ("t.method_callees", Flag),
            ("t.method_ops", Flag),
            ("t.methods", Flag),
            ("t.named", Flag),
            ("t.next_local", Flag),
            ("t.next_task_scope", Flag),
            ("t.open_loops", Flag),
            ("t.optional_results", Flag),
            ("t.overflow_traps", Flag),
            ("t.overrides", Flag),
            ("t.own_probes", Flag),
            ("t.passed_unused", Flag),
            ("t.passed_used", Flag),
            ("t.permit_passes", Flag),
            ("t.place_receivers", Flag),
            ("t.place_types", Flag),
            ("t.probe_epoch", Flag),
            ("t.probe_epochs", Flag),
            ("t.probes", Flag),
            ("t.program", Flag),
            ("t.proof_errors", Flag),
            ("t.ranges", Flag),
            ("t.receiver_arg", Flag),
            ("t.recording", Flag),
            ("t.requirement_call", Flag),
            ("t.resolved_methods", Flag),
            ("t.rest_lists", Flag),
            ("t.ret", Flag),
            ("t.revisions", Flag),
            ("t.runtime_globals", Flag),
            ("t.seq_borrow", Flag),
            ("t.service_call", Flag),
            ("t.service_fields", Flag),
            ("t.service_init", Flag),
            ("t.sibling_permits", Flag),
            ("t.sigs", Interface),
            ("t.started_task", Flag),
            ("t.statement_task", Flag),
            ("t.task_call", Flag),
            ("t.task_groups", Flag),
            ("t.task_origins", Flag),
            ("t.task_scopes", Flag),
            ("t.test_errors", Flag),
            ("t.test_returns", Flag),
            ("t.type_bounds", Flag),
            ("t.type_scope", Flag),
            ("t.types", Flag),
            ("t.undecided_waits", Flag),
            ("t.wait_handles", Flag),
            ("t.wait_sites", Flag),
            ("t.waiting", Flag),
            ("t.waiting_methods", Flag),
            ("t.warnings", Flag),
            ("t.yielded", Flag),
        ],
    ),
    // check D(first)'s types part.
    (
        "check_state.lsc",
        "fn csPutEnv(",
        &[
            ("c.relative", Flag),
            ("env.aliases", Flag),
            ("env.builtin_errors", Flag),
            ("env.cases", Flag),
            ("env.definition_at", Flag),
            ("env.definitions", Flag),
            ("env.derived", Flag),
            ("env.errors", Flag),
            ("env.field_cache", Flag),
            ("env.fitting_keys", Flag),
            ("env.implementations", Flag),
            ("env.implemented", Flag),
            ("env.interface_nodes", Flag),
            ("env.interfaces", Flag),
            ("env.interned", Flag),
            ("env.invariant_params", Flag),
            ("env.iterator_items", Flag),
            ("env.key_types", Flag),
            ("env.kinds", Flag),
            ("env.measures", Flag),
            ("env.plain_types", Flag),
            ("env.program", Flag),
            ("env.seq_types", Flag),
            ("env.services", Flag),
            ("env.storage_types", Flag),
            ("env.stored_types", Flag),
            ("env.struct_bounds", Flag),
            ("env.task_types", Flag),
            ("env.types", Flag),
        ],
    ),
    // check D(first).
    (
        "check_cache.lsc",
        "fn checkFirstPart(",
        &[
            ("layout.bases", Flag),
            ("layout.end", Flag),
            ("layout.prefixes", Flag),
            ("start.env", Flag),
            ("start.externs", Flag),
            ("start.library", Flag),
            ("start.ops", Flag),
            ("start.program", Flag),
            ("start.typer", Flag),
        ],
    ),
    // check D(first)'s declarations part.
    ("check_cache.lsc", "fn checkDeclDigest(", &[("start.program", Interface)]),
    // a check run's key.
    ("check_cache.lsc", "fn checkRunKey(", &[("run.fids", Own)]),
    // a check run's kept job's key.
    ("check_cache.lsc", "fn checkJobKey(", &[("run.fids", Own)]),
    // a check group's content: its slot.
    ("check_cache.lsc", "fn checkSlotDigest(", &[("layout.bases", Own)]),
    // fn checkOwnedDigest(: reads no field of its parameters.
    ("check_cache.lsc", "fn checkOwnedDigest(", &[]),
    // a check group's content: each node (single writer shared by `csPutOwnNode`
    // and `csPutSlotNodes`).
    (
        "check_cache.lsc",
        "fn csPutOwnNodeIn(",
        &[
            ("c.layout", Own),
            ("c.relative", Flag),
            ("cur.expr_file_i", Own),
            ("cur.fast", Own),
            ("cur.has_call_labels", Own),
            ("cur.has_const_uses", Own),
            ("cur.has_defaults", Own),
            ("cur.has_expr_files", Own),
            ("cur.has_filled_left_out", Own),
            ("cur.has_filled_owners", Own),
            ("cur.has_more", Own),
            ("cur.has_names", Own),
            ("cur.has_prefixes", Own),
            ("cur.has_reordered", Own),
            ("cur.has_rest_lists", Own),
            ("cur.has_takers", Own),
            ("cur.has_wait_sites", Own),
            ("cur.item_has_start", Own),
            ("cur.item_hi", Own),
            ("cur.item_i", Own),
            ("cur.item_lo", Own),
            ("cur.item_name", Own),
            ("cur.item_start", Own),
            ("cur.k", Own),
            ("cur.mod_base", Own),
            ("cur.mod_files", Own),
            ("cur.mod_ids", Own),
            ("cur.mod_prefix", Own),
            ("cur.own_lines", Own),
            ("program.call_labels", Own),
            ("program.const_uses", Own),
            ("program.defaults", Own),
            ("program.filled_left_out", Own),
            ("program.filled_owners", Own),
            ("program.more", Own),
            ("program.names", Own),
            ("program.nodes", Own),
            ("program.reordered", Own),
            ("program.takers", Own),
            ("tables.rest_lists", Own),
            ("tables.wait_sites", Own),
        ],
    ),
    // a check group's content: the signatures it can name.
    ("check_cache.lsc", "fn checkSigDigests(", &[("start.program", Interface), ("start.typer", Interface)]),
    // a check group's content: the free functions it can name.
    (
        "check_cache.lsc",
        "fn checkNameDigests[",
        &[("start.program", Interface), ("start.typer", Interface), ("units.bases", Own)],
    ),
    // a check group's content: the structs it can reach (overlapped prep + per-unit pass).
    (
        "check_cache.lsc",
        "fn checkTypeReachPrep[",
        &[("start.env", Interface), ("start.program", Interface), ("start.typer", Interface)],
    ),
    ("check_cache.lsc", "fn checkTypeReachUnits[", &[("prep.deep", Interface), ("prep.methods", Interface)]),
    // a module's end facts' key; the codec unit's from the codecs' start,
    // this build's own section.
    (
        "check_stops.lsc",
        "fn checkStopsKey(",
        &[
            ("cache.own", Flag),
            ("cache.relocate", Flag),
            ("place.codec_from", Own),
            ("place.codec_to", Own),
            ("place.on", Own),
        ],
    ),
    // a module's end facts' key: its appended sections.
    (
        "check_stops.lsc",
        "fn checkStopsSections(",
        &[
            ("program.names", Own),
            ("program.nodes", Own),
            ("typed.calls", Own),
            ("typed.env", Own),
            ("typed.methods", Own),
            ("typed.types", Own),
        ],
    ),
    // a module's uses verdict's key.
    ("check_stops.lsc", "fn checkUsesKey(", &[("cache.own", Flag)]),
    // a module's uses verdict's key: today's whole env.
    (
        "check_stops.lsc",
        "fn checkUsesEnvDigest(",
        &[("env.definitions", Flag), ("env.interned", Flag), ("env.types", Flag)],
    ),
    // fn checkUsesFullKey(: reads no field of its parameters.
    ("check_stops.lsc", "fn checkUsesFullKey(", &[]),
    // fn checkWaitsDigests(: reads no field of its parameters.
    ("check_module_keys.lsc", "fn checkWaitsDigests(", &[]),
    // a check group's content under the module keys: its names' waiting bits.
    (
        "check_module_keys.lsc",
        "fn checkModuleContents(",
        &[("names.all_waits", Callee), ("names.waits", Callee)],
    ),
    // the function-value fallback.
    ("check_module_keys.lsc", "fn checkTakesFunctionValue(", &[("program.nodes", Own)]),
    // a run's unchained key under the module keys: what it gave the runs
    // after it, by type text (its own outputs).
    (
        "check_module_keys.lsc",
        "fn checkCanonicalCross(",
        &[
            ("env.field_cache", Own),
            ("env.fitting_keys", Own),
            ("env.key_types", Own),
            ("env.plain_types", Own),
            ("env.seq_types", Own),
            ("env.storage_types", Own),
            ("env.stored_types", Own),
            ("env.task_types", Own),
            ("env.types", Own),
            ("t.closure_definitions", Own),
            ("t.closures", Own),
            ("t.detached_starts", Own),
            ("t.runtime_globals", Own),
            ("t.started_task", Own),
            ("t.test_returns", Own),
        ],
    ),
    // a module's uses key under the module keys: a fixed tag.
    ("check_module_keys.lsc", "fn checkUsesModuleTag(", &[]),
    // a run's unchained key: its job key under the module keys' D and its
    // canonical cross; reads no field of its parameters.
    ("check_module_keys.lsc", "fn checkUnchainedRunKey(", &[]),
];

/// The lines of the function of `text` whose header starts with `header`:
/// from that line up to the next top-level `fn`, `pub fn` or `struct`.
fn key_function_lines<'a>(text: &'a str, header: &str) -> Option<Vec<&'a str>> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|line| line.starts_with(header))?;
    let end = lines[start + 1..]
        .iter()
        .position(|line| {
            line.starts_with("fn ") || line.starts_with("pub fn ") || line.starts_with("struct ")
        })
        .map_or(lines.len(), |at| start + 1 + at);
    Some(lines[start..end].to_vec())
}

fn key_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The parameter names of the function `lines` (`key_function_lines`):
/// each `name: ` of its header, up to its `) ->` or `):`.
fn key_params(lines: &[&str]) -> Vec<String> {
    let joined: String = lines.iter().take(40).map(|l| l.trim()).collect::<Vec<_>>().join(" ");
    let header = [") ->", "):"]
        .iter()
        .filter_map(|end| joined.find(end))
        .min()
        .map_or(joined.as_str(), |at| &joined[..at]);
    let mut out = Vec::new();
    for (at, _) in header.match_indices(": ") {
        let before = &header[..at];
        let start = before.rfind(|c: char| !key_ident_char(c)).map_or(0, |p| p + 1);
        let name = &before[start..];
        let lead = before[..start].chars().last();
        let lead_ok = matches!(lead, None | Some('(') | Some(' '));
        if !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
            && lead_ok
        {
            out.push(name.to_string());
        }
    }
    out
}

/// Every `<parameter>.<field>` the function `lines` reads that is not a
/// method call, outside comments, sorted and once each.
fn key_inputs_read(lines: &[&str]) -> Vec<String> {
    let params = key_params(lines);
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let starts = (chars[at].is_ascii_lowercase() || chars[at] == '_')
                && (at == 0 || !key_ident_char(chars[at - 1]));
            if !starts {
                at += 1;
                continue;
            }
            let mut end = at;
            while end < chars.len()
                && (chars[end].is_ascii_lowercase() || chars[end].is_ascii_digit() || chars[end] == '_')
            {
                end += 1;
            }
            let first: String = chars[at..end].iter().collect();
            if end < chars.len() && chars[end] == '.' && params.contains(&first) {
                let field_start = end + 1;
                let mut field_end = field_start;
                if field_end < chars.len()
                    && (chars[field_end].is_ascii_lowercase() || chars[field_end] == '_')
                {
                    while field_end < chars.len()
                        && (chars[field_end].is_ascii_lowercase()
                            || chars[field_end].is_ascii_digit()
                            || chars[field_end] == '_')
                    {
                        field_end += 1;
                    }
                    let whole_word = field_end >= chars.len() || !key_ident_char(chars[field_end]);
                    let called = field_end < chars.len() && chars[field_end] == '(';
                    if whole_word && !called {
                        let field: String = chars[field_start..field_end].iter().collect();
                        out.push(format!("{first}.{field}"));
                    }
                }
            }
            at = end.max(at + 1);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// What the table (`KEY_INPUTS`) and `files` (each a compiler/lsc file's
/// name and text) disagree on: each input a listed function reads with no
/// row, each row it no longer reads, and each listed function not found.
fn key_inputs_unclassified(files: &[(String, String)]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (file, header, rows) in KEY_INPUTS {
        let Some((_, text)) = files.iter().find(|(name, _)| name == file) else {
            wrong.push(format!("{file}: not read"));
            continue;
        };
        let Some(lines) = key_function_lines(text, header) else {
            wrong.push(format!("{file}: no `{header}`"));
            continue;
        };
        let read = key_inputs_read(&lines);
        for input in &read {
            if !rows.iter().any(|(listed, _)| listed == input) {
                wrong.push(format!("{file} `{header}`: reads `{input}`, which has no row"));
            }
        }
        for (listed, _) in rows.iter() {
            if !read.iter().any(|input| input == listed) {
                wrong.push(format!("{file} `{header}`: no longer reads `{listed}`: drop its row"));
            }
        }
    }
    wrong
}

fn key_input_files() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc");
    let mut files = Vec::new();
    for (file, _, _) in KEY_INPUTS {
        if files.iter().any(|(name, _): &(String, String)| name == file) {
            continue;
        }
        files.push((file.to_string(), std::fs::read_to_string(dir.join(file)).unwrap()));
    }
    files
}

/// Every input digested into lowering's G, a run's head, its own and outer
/// parts and module key, and check's D(first), run keys, contents, end and
/// uses keys has a row that classifies it (`KEY_INPUTS`): a new input
/// fails here until someone says what it is. Each function is matched by its lines
/// in its file.
#[test]
fn every_key_input_is_classified() {
    let wrong = key_inputs_unclassified(&key_input_files());
    assert!(
        wrong.is_empty(),
        "{wrong:#?}\nclassify each input a key digests in KEY_INPUTS (tests/compiler_lsc_check_cache.rs): \
         own module, interface read, callee fact or program flag; one that is a callee fact or a program \
         flag reaches a per-module key only through the module keys' own parts"
    );
    let rows: usize = KEY_INPUTS.iter().map(|(_, _, rows)| rows.len()).sum();
    assert!(rows > 300, "the table lost its rows: {rows}");
    for class in [Own, Interface, Callee, Flag] {
        assert!(KEY_INPUTS.iter().any(|(_, _, rows)| rows.iter().any(|(_, c)| *c == class)), "{class:?}");
    }
}

/// An input added to a digest with no row fails: a copy of check_state.lsc
/// whose `csPutTyperWith` writes one more field of the typer, and a copy of
/// lower_cache.lsc whose `globalDigest` writes one more of the lowering.
#[test]
fn an_unclassified_key_input_fails() {
    for (file, header, pasted, input) in [
        (
            "check_state.lsc",
            "fn csPutTyperWith(",
            "  putInt(mut out, t.brand_new_state)\n",
            "t.brand_new_state",
        ),
        ("lower_cache.lsc", "fn globalDigest(", "  digText(mut out, l.brand_new_fact)\n", "l.brand_new_fact"),
    ] {
        let mut files = key_input_files();
        let (_, text) = files.iter_mut().find(|(name, _)| name == file).unwrap();
        // The first line of the body: past the header's `) ->` or `):`.
        let start = text.find(&format!("\n{header}")).unwrap() + 1;
        let sig_end = [") ->", "):"].iter().filter_map(|end| text[start..].find(end)).min().unwrap();
        let at = start + sig_end + text[start + sig_end..].find('\n').unwrap() + 1;
        text.insert_str(at, pasted);
        let wrong = key_inputs_unclassified(&files);
        assert!(
            wrong.iter().any(|w| w.contains(&format!("reads `{input}`, which has no row"))),
            "{file}: a pasted read of `{input}` passed: {wrong:#?}"
        );
    }
}

/// Writes `files` (path, text) under `directory`, making their folders.
fn mk_files(directory: &Path, files: &[(&str, &str)]) {
    for (path, source) in files {
        let at = directory.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, source).unwrap();
    }
}

/// The output `mk_build` wrote.
fn mk_out(directory: &Path) -> Vec<u8> {
    std::fs::read(directory.join("out-mk/out")).unwrap()
}

/// `on`'s output after `change`, against a build of the same tree with no
/// cache, and the end-miss lines of the `on` build.
fn mk_on_after(directory: &Path, change: impl Fn(&Path)) -> (Vec<String>, String) {
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on")];
    let first = mk_build(directory, &cache, &vars);
    assert!(first.status.success(), "{}", text(&first.stderr));
    change(directory);
    let second = mk_build(directory, &cache, &vars);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let kept = mk_out(directory);
    let fresh = mk_build(directory, &directory.join("cache-none"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(fresh.status.success(), "{}", text(&fresh.stderr));
    assert!(
        kept == mk_out(directory),
        "LSC_MODULE_KEYS=on gave other bytes than a build without the cache: {err}"
    );
    (mk_lines(&second, "check end-miss "), err)
}

/// A type alias in `low` retargeted from `Conn` to `Pool`, both of which
/// have `peek`: `mid`, unchanged, calls `peek` on a `Handle`. Its kept
/// job's key leaves the aliases to its recorded reads, so a key made from
/// it alone would keep `mid`'s end facts naming `Conn.peek`. Under
/// `LSC_MODULE_KEYS=on` the unchained key holds the module keys' D, which
/// the alias moves: `mid`'s end facts are made again, and the build gives
/// the bytes a build without the cache gives.
#[test]
fn an_alias_retargeted_elsewhere_moves_the_unchained_key() {
    let directory = scratch("mk-alias");
    mk_program(&directory);
    edit(
        &directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub struct Conn:\n  n: int\n\n  fn peek(self) -> int:\n    self.n\n\npub struct Pool:\n  n: int\n\n  \
         fn peek(self) -> int:\n    self.n.add(1, saturate)\n\npub type Handle = Conn\n\npub fn make() -> Handle:\n  \
         Conn(n: 5)\n\npub fn boxed(",
    );
    edit(
        &directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "pub fn peeked(h: low.Handle) -> int:\n  h.peek()\n\npub fn relay() -> int:\n",
    );
    edit(
        &directory,
        "main.lsc",
        "fn main[log]():\n",
        "fn main[log]():\n  log(mid.peeked(low.make()).text())\n",
    );
    let (end_missed, err) = mk_on_after(&directory, |d| {
        edit(d, "low/low.lsc", "pub type Handle = Conn\n", "pub type Handle = Pool\n");
        edit(d, "low/low.lsc", "  Conn(n: 5)\n", "  Pool(n: 5)\n");
    });
    assert!(end_missed.iter().any(|m| m == "mid"), "{end_missed:?}: {err}");
}

/// A method that comes to wait (`low.Box.get`), with the calls that wait
/// on it: under `LSC_MODULE_KEYS=on` the module keys' D holds methods'
/// waiting bits, so the end facts of `mid`, which reads it, are made
/// again, and the build gives the bytes a build without the cache gives.
#[test]
fn a_method_made_to_wait_moves_the_unchained_keys() {
    let directory = scratch("mk-method-waits");
    mk_program(&directory);
    edit(
        &directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub struct Cell:\n  n: int\n\n  fn get(self) -> int:\n    self.n\n\npub fn total(c: Cell) -> int:\n  c.get()\n\n\
         pub fn boxed(",
    );
    edit(
        &directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "pub fn sum() -> int:\n  low.total(low.Cell(n: 2))\n\npub fn relay() -> int:\n",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(mid.sum().text())\n");
    let (end_missed, err) = mk_on_after(&directory, |d| {
        edit(
            d,
            "low/low.lsc",
            "  fn get(self) -> int:\n    self.n\n",
            "  fn get(self) -> int:\n    ch = Channel<int>(capacity: 1)\n    _ <= ch.send(1)\n    _ <= ch.receive()\n    self.n\n",
        );
        edit(d, "low/low.lsc", "  c.get()\n", "  got <= c.get()\n  got\n");
        edit(
            d,
            "mid/mid.lsc",
            "  low.total(low.Cell(n: 2))\n",
            "  got <= low.total(low.Cell(n: 2))\n  got\n",
        );
        edit(d, "main.lsc", "  log(mid.sum().text())\n", "  s <= mid.sum()\n  log(s.text())\n");
    });
    assert!(end_missed.iter().any(|m| m == "mid"), "{end_missed:?}: {err}");
}

/// `mk_program` with methods: `low` declares `Cell` with `get`, and
/// `mid`'s `sum` calls `get` on a `Cell`; main.lsc prints it.
fn mm_program(directory: &Path) {
    mk_program(directory);
    edit(
        directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub struct Cell:\n  n: int\n\n  fn get(self) -> int:\n    self.n\n\npub fn boxed(",
    );
    edit(
        directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "pub fn sum() -> int:\n  c = low.Cell(n: 2)\n  c.get()\n\npub fn relay() -> int:\n",
    );
    edit(directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(mid.sum().text())\n");
}

/// How many `check miss` lines a build's log has.
fn mk_miss_count(output: &Output) -> usize {
    mk_lines(output, "check miss ").len()
}

/// A new method on a type (kind 8), which nothing calls: today's D holds
/// every method's signature and declaration, so it moves and every run
/// misses. Under `LSC_MODULE_KEYS=on` the module keys' D holds no method
/// (`csPutTyperWith`'s `methods`), and each group keys the methods it can
/// name (`checkMethodDigests`): only `low`, which declares it, misses, and
/// the build gives the bytes a build without the cache gives. The same
/// holds for a method put before `get` in `Cell`, whose `get` `mid` calls:
/// `get`'s digest holds no position, so `mid` keeps its runs.
#[test]
fn a_new_method_moves_only_the_check_groups_that_name_it() {
    let new_method = |d: &Path| {
        edit(
            d,
            "low/low.lsc",
            "pub struct Box:\n  n: int\n",
            "pub struct Box:\n  n: int\n\n  fn probe(self) -> int:\n    self.n\n",
        );
    };
    let off_dir = scratch("mm-kind8-off");
    mm_program(&off_dir);
    let off_cache = off_dir.join("cache");
    let off_vars = [("LSC_MODULE_KEYS", "off")];
    let before = mk_build(&off_dir, &off_cache, &off_vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    new_method(&off_dir);
    let after = mk_build(&off_dir, &off_cache, &off_vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_ne!(mk_d(&before), mk_d(&after), "today's D holds every method");
    let off_missed = mk_missed(&after);
    assert!(off_missed.iter().any(|m| m == "mid"), "{off_missed:?}");

    let on_dir = scratch("mm-kind8-on");
    mm_program(&on_dir);
    let on_cache = on_dir.join("cache");
    let on_vars = [("LSC_MODULE_KEYS", "on")];
    let cold = mk_build(&on_dir, &on_cache, &on_vars);
    assert!(cold.status.success(), "{}", text(&cold.stderr));
    new_method(&on_dir);
    let warm = mk_build(&on_dir, &on_cache, &on_vars);
    let err = text(&warm.stderr);
    assert!(warm.status.success(), "{err}");
    assert_eq!(mk_module_d(&cold), mk_module_d(&warm), "the module keys' D moved: {err}");
    assert_eq!(mk_missed(&warm), ["low"], "{err}");
    eprintln!(
        "kind 8 check misses: off {} ({:?}), on {} ({:?})",
        mk_miss_count(&after),
        off_missed,
        mk_miss_count(&warm),
        mk_missed(&warm)
    );
    let kept = mk_out(&on_dir);
    let fresh = mk_build(&on_dir, &on_dir.join("cache-none"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(fresh.status.success(), "{}", text(&fresh.stderr));
    assert!(kept == mk_out(&on_dir), "LSC_MODULE_KEYS=on gave other bytes than a build without the cache");

    // A method before `get` in `Cell`.
    edit(
        &on_dir,
        "low/low.lsc",
        "  fn get(self) -> int:\n",
        "  fn first(self) -> int:\n    self.n\n\n  fn get(self) -> int:\n",
    );
    let again = mk_build(&on_dir, &on_cache, &on_vars);
    let err = text(&again.stderr);
    assert!(again.status.success(), "{err}");
    assert_eq!(mk_missed(&again), ["low"], "{err}");
}

/// A method added under a name another group calls on another type:
/// `Box.get`, beside `Cell.get`, which `mid` calls. `mid`'s methods part
/// holds every `T.get`, so it misses too, and the build gives the bytes a
/// build without the cache gives.
#[test]
fn a_new_method_under_a_called_name_moves_the_groups_that_call_it() {
    let directory = scratch("mm-same-name");
    mm_program(&directory);
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on")];
    let first = mk_build(&directory, &cache, &vars);
    assert!(first.status.success(), "{}", text(&first.stderr));
    edit(
        &directory,
        "low/low.lsc",
        "pub struct Box:\n  n: int\n",
        "pub struct Box:\n  n: int\n\n  fn get(self) -> int:\n    self.n\n",
    );
    let second = mk_build(&directory, &cache, &vars);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let missed = mk_missed(&second);
    assert!(missed.iter().any(|m| m == "mid"), "{missed:?}: {err}");
    assert!(!missed.iter().any(|m| m == "far" || m == "zed"), "{missed:?}: {err}");
    let kept = mk_out(&directory);
    let fresh = mk_build(&directory, &directory.join("cache-none"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(fresh.status.success(), "{}", text(&fresh.stderr));
    assert!(kept == mk_out(&directory), "LSC_MODULE_KEYS=on gave other bytes than a build without the cache");
}

/// The contracts' fallback (`checkContractNames`): `low`'s `size` takes a
/// `T fits HasArea`, an interface with `area`, and `mid` passes it a
/// `Tile`, naming neither `area` nor `Tile`. `area` taken from `Tile`
/// leaves it no longer fitting, so `mid` no longer checks. Every group keys
/// each `T.m` whose `m` a contract holds, so `mid` misses and fails as a
/// build without the cache fails; without the contracts' digest its kept
/// run would pass.
#[test]
fn a_method_taken_from_a_type_that_fits_a_contract_moves_the_groups_that_fit_it() {
    let directory = scratch("mm-contract");
    mk_program(&directory);
    edit(
        &directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub interface HasArea:\n  fn area(self) -> int\n\npub struct Tile:\n  n: int\n\n  fn area(self) -> int:\n    self.n\n\n\
         pub fn size<T fits HasArea>(x: T) -> int:\n  x.area()\n\npub fn tile() -> Tile:\n  Tile(n: 1)\n\npub fn boxed(",
    );
    edit(
        &directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "pub fn measure() -> int:\n  low.size(low.tile())\n\npub fn relay() -> int:\n",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(mid.measure().text())\n");
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on")];
    let first = mk_build(&directory, &cache, &vars);
    assert!(first.status.success(), "{}", text(&first.stderr));
    edit(
        &directory,
        "low/low.lsc",
        "pub struct Tile:\n  n: int\n\n  fn area(self) -> int:\n    self.n\n",
        "pub struct Tile:\n  n: int\n",
    );
    let fresh = mk_build(&directory, &directory.join("cache-none"), &[("LSC_BUILD_CACHE", "off")]);
    let fresh_err = text(&fresh.stderr);
    assert!(!fresh.status.success(), "a build without the cache checks it: {fresh_err}");
    assert!(fresh_err.contains("mid.lsc") && fresh_err.contains("area"), "{fresh_err}");
    let second = mk_build(&directory, &cache, &vars);
    let err = text(&second.stderr);
    // A failing check logs no miss line for the run it stops at, so this
    // asks only that `mid` was not kept (without the contracts' digest the
    // log says `check hit mid`).
    assert!(!mk_lines(&second, "check hit ").iter().any(|m| m == "mid"), "`mid` kept its run: {err}");
    assert!(!second.status.success(), "a kept run passed a `Tile` that no longer fits `HasArea`: {err}");
    assert!(err.contains("mid.lsc") && err.contains("area"), "{err}");
}

/// The probe names (`checkMethodProbes`): the typer looks up `next`,
/// `each` and the others by no name a group's text holds (a `for` over a
/// value finds its type's `next`), so every group keys each `T.m` whose `m`
/// is one. `low` declares `Counter` with a `next` no contract holds; its
/// `next` changes its result, and `far`'s methods part, though `far`
/// names neither `Counter` nor `next`, moves. With the probe list empty it
/// would not.
#[test]
fn a_probe_method_changed_moves_every_groups_methods_part() {
    let directory = scratch("mm-probe");
    mk_program(&directory);
    edit(
        &directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub struct Counter:\n  n: int\n\n  fn next(mut self) -> int | End:\n    End\n\npub fn boxed(",
    );
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on"), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
    let part = |output: &Output| -> String {
        mk_lines(output, "check module key part ")
            .into_iter()
            .find(|l| l.starts_with("far ") && l.contains(" methods "))
            .unwrap_or_else(|| panic!("no methods part of far: {}", text(&output.stderr)))
    };
    let before = mk_build(&directory, &cache, &vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    edit(
        &directory,
        "low/low.lsc",
        "  fn next(mut self) -> int | End:\n",
        "  fn next(mut self) -> str | End:\n",
    );
    let after = mk_build(&directory, &cache, &vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_ne!(part(&before), part(&after), "far's methods part does not hold `Counter.next`");
}

/// The methods parts hold no position: `low`'s and `mid`'s are the same in
/// a program where another module sits before them, under `on` and
/// `verify`.
#[test]
fn the_check_methods_parts_are_the_same_where_a_module_sits_elsewhere() {
    for mode in ["on", "verify"] {
        let vars = [("LSC_MODULE_KEYS", mode), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
        let plain = scratch(&format!("mm-place-{mode}"));
        mm_program(&plain);
        let shifted = scratch(&format!("mm-place-shifted-{mode}"));
        mk_program_shifted(&shifted);
        // `mm_program`'s edits over the shifted program.
        edit(
            &shifted,
            "low/low.lsc",
            "pub fn boxed(",
            "pub struct Cell:\n  n: int\n\n  fn get(self) -> int:\n    self.n\n\npub fn boxed(",
        );
        edit(
            &shifted,
            "mid/mid.lsc",
            "pub fn relay() -> int:\n",
            "pub fn sum() -> int:\n  c = low.Cell(n: 2)\n  c.get()\n\npub fn relay() -> int:\n",
        );
        edit(&shifted, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(mid.sum().text())\n");
        let a = mk_build(&plain, &plain.join("cache"), &vars);
        let b = mk_build(&shifted, &shifted.join("cache"), &vars);
        assert!(a.status.success(), "{}", text(&a.stderr));
        assert!(b.status.success(), "{}", text(&b.stderr));
        let parts = |output: &Output| -> Vec<String> {
            let mut out: Vec<String> = mk_lines(output, "check module key part ")
                .into_iter()
                .filter(|l| (l.starts_with("low ") || l.starts_with("mid ")) && l.contains(" methods "))
                .collect();
            out.sort();
            out
        };
        let (pa, pb) = (parts(&a), parts(&b));
        assert!(pa.iter().any(|l| l.starts_with("mid ")), "{mode}: no methods part: {}", text(&a.stderr));
        assert_eq!(pa, pb, "{mode}: a methods part moved with its module's place");
    }
}

/// The unchained keys write the types a run gave the runs after it by
/// text, not by their index in the joined program's type table: `low`, an
/// earlier module, interns one more type, so every later type's index
/// moves, and `zed`, which interns one too, keeps its unchained keys.
#[test]
fn the_unchained_run_keys_are_the_same_where_an_earlier_module_interns_a_type() {
    let directory = scratch("mk-unchained-types");
    mk_program(&directory);
    edit(
        &directory,
        "zed/zed.lsc",
        "pub fn fetch() -> int:\n",
        "pub fn mixed() -> str:\n  (_, named, _) = (2, \"zed\", 2.5)\n  named\n\npub fn fetch() -> int:\n",
    );
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "on"), ("LSC_TEST_CHECK_VERIFY", "module-key-parts")];
    let before = mk_build(&directory, &cache, &vars);
    assert!(before.status.success(), "{}", text(&before.stderr));
    edit(&directory, "low/low.lsc", "  b.n\n", "  (_, n, _, _) = (1, b.n, true, 2.5)\n  n\n");
    let after = mk_build(&directory, &cache, &vars);
    assert!(after.status.success(), "{}", text(&after.stderr));
    let zed = |output: &Output| -> Vec<String> {
        let mut out: Vec<String> = mk_lines(output, "check module key part ")
            .into_iter()
            .filter(|l| l.starts_with("zed ") && l.contains(" unchained "))
            .collect();
        out.sort();
        out
    };
    assert!(!zed(&before).is_empty(), "{}", text(&before.stderr));
    assert_eq!(zed(&before), zed(&after), "{}", text(&after.stderr));
}

/// A uses verdict the module key keeps skips the module's walk, whose one
/// side effect is the types it interns: `mid` holds `Pair<Weird>`, whose
/// field type `List<Weird>` `far` alone interns in build A, and build B
/// drops `far`'s use and interns a type nowhere else interned, so today's
/// uses key (the whole env's digest) misses for every module. Under `verify` (as in CI) a verdict only the module
/// key holds is checked against that walk (`checkModuleUses`): `mid`'s is a
/// new-key-only hit in B, compared, with no difference, as the walk interns
/// nothing there. A walk that did is
/// a difference, which fails the build (the `module-uses` case of
/// `a_check_module_key_difference_fails_the_check_in_ci`).
#[test]
fn verify_compares_a_kept_uses_verdict_with_the_walk_and_finds_it_clean() {
    let directory = scratch("mk-uses-intern");
    mk_files(
        &directory,
        &[
            ("low/low.lsc", "pub struct Weird:\n  w: int\n\npub struct Pair<T>:\n  items: List<T>\n"),
            ("mid/mid.lsc", "import low\n\npub fn count(p: low.Pair<low.Weird>) -> int:\n  0\n"),
            (
                "far/far.lsc",
                "import low\n\npub fn many() -> int:\n  ws: List<low.Weird> = [low.Weird(w: 1)]\n  ws.length()\n",
            ),
            ("main.lsc", "import mid\nimport far\n\nfn main[log]():\n  log(far.many().text())\n"),
        ],
    );
    let cache = directory.join("cache");
    let vars = [("LSC_MODULE_KEYS", "verify"), ("CI", "1")];
    let a = mk_build(&directory, &cache, &vars);
    assert!(a.status.success(), "{}", text(&a.stderr));
    edit(
        &directory,
        "far/far.lsc",
        "  ws: List<low.Weird> = [low.Weird(w: 1)]\n  ws.length()\n",
        "  (_, w, _, _) = (1, low.Weird(w: 1).w, true, 2.5)\n  w\n",
    );
    let b = mk_build(&directory, &cache, &vars);
    let err = text(&b.stderr);
    assert!(b.status.success(), "{err}");
    let said = mk_verify_line(&b).unwrap_or_else(|| panic!("no verify line: {err}"));
    assert!(said.contains(" 0 differences"), "{said}");
    // `mid`'s uses verdict was a new-key-only hit, and its walk compared clean.
    let uses = said
        .split(", uses ")
        .nth(1)
        .and_then(|rest| rest.split(':').next())
        .unwrap_or_else(|| panic!("no uses part: {said}"));
    let counts: Vec<usize> = uses.split('/').map(|n| n.parse().unwrap()).collect();
    assert!(counts[0] >= 1, "no uses verdict was a new-key-only hit: {said}");
    assert_eq!(counts[1], 0, "{said}");
    let hits: usize = said.split(' ').next().unwrap().parse().unwrap();
    assert!(said.contains(&format!("{hits} new-key-only hits ({hits} compared)")), "{said}");
}

/// A run checked in order, not merged from its job, reads what earlier
/// runs wrote (their closures and closure definitions, detached starts),
/// which neither its content nor its cross holds: its end facts and uses
/// verdict keep its chained key (`checkModuleChained`). `mid` passes a
/// closure literal to `low`'s block function `twice`, whose body changes:
/// under `LSC_MODULE_KEYS=on`, `mid`'s end facts are made again, the build
/// gives the bytes a build without the cache gives, and the count of runs
/// on their chained keys is logged.
#[test]
fn a_run_that_reads_an_earlier_modules_closure_keeps_the_later_records_correct() {
    let directory = scratch("mk-closure-reads");
    mk_program(&directory);
    edit(
        &directory,
        "low/low.lsc",
        "pub fn boxed(",
        "pub fn twice(x: int, f: (int) -> int) -> int:\n  f(f(x))\n\npub fn boxed(",
    );
    edit(
        &directory,
        "mid/mid.lsc",
        "pub fn relay() -> int:\n",
        "pub fn plusTwo(x: int) -> int:\n  low.twice(x): y => y.add(1, saturate)\n\npub fn relay() -> int:\n",
    );
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(mid.plusTwo(1).text())\n");
    let (end_missed, err) = mk_on_after(&directory, |d| {
        edit(d, "low/low.lsc", "  f(f(x))\n", "  f(f(f(x)))\n");
    });
    assert!(end_missed.iter().any(|m| m == "mid"), "{end_missed:?}: {err}");
    let chained: usize = err
        .lines()
        .filter_map(|l| {
            l.strip_prefix("lsc build: check module keys on: runs on their chained keys for end and uses: ")
        })
        .find_map(|rest| rest.split(" checked in order").next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no chained count: {err}"));
    assert!(chained >= 1, "no run checked in order took its chained key: {err}");
}

/// The two numbers of a build's `check module keys on: runs on their
/// chained keys for end and uses: N checked in order, M hits ...` line.
fn mk_chained_counts(err: &str) -> (usize, usize) {
    let rest = err
        .lines()
        .find_map(|l| {
            l.strip_prefix("lsc build: check module keys on: runs on their chained keys for end and uses: ")
        })
        .unwrap_or_else(|| panic!("no chained count: {err}"));
    let in_order = rest.split(" checked in order").next().and_then(|n| n.parse().ok());
    let no_pack = rest.split(", ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok());
    match (in_order, no_pack) {
        (Some(a), Some(b)) => (a, b),
        _ => panic!("chained counts unreadable: {rest}"),
    }
}

/// Removes the unchained keys' pack from `cache`: each stored entry whose
/// bytes name its kind (`checkUnchainedPackKind`). Returns how many.
fn mk_remove_unchained_pack(cache: &Path) -> usize {
    let kind = b"check-unchained-pack";
    let mut removed = 0;
    let mut stack = vec![cache.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else if std::fs::read(&path).is_ok_and(|b| b.windows(kind.len()).any(|w| w == kind)) {
                std::fs::remove_file(&path).unwrap();
                removed += 1;
            }
        }
    }
    removed
}

/// Hits whose chained key the unchained keys' pack holds no value for keep
/// their chained key and are counted apart from the runs checked in order
/// (`checkModuleChained`'s `no_pack`): an `on` build after the pack is
/// removed counts them, and the next `on` build counts the same hits there
/// again, since a hit with no pack value gives the pack none, and counts
/// no more runs as checked in order.
#[test]
fn hits_the_unchained_pack_has_no_value_for_are_counted_apart() {
    let directory = scratch("mk-chained-no-pack");
    mk_program(&directory);
    let cache = directory.join("cache");
    let on = [("LSC_MODULE_KEYS", "on")];
    let warm = mk_build(&directory, &cache, &on);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    assert!(mk_remove_unchained_pack(&cache) >= 1, "no unchained pack was stored");
    edit(&directory, "zed/zed.lsc", "  text.length()\n", "  text.length().add(1, saturate)\n");
    let first = mk_build(&directory, &cache, &on);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    let (in_order, no_pack) = mk_chained_counts(&err);
    assert!(no_pack >= 1, "no hit without a pack value was counted: {err}");
    edit(
        &directory,
        "zed/zed.lsc",
        "  text.length().add(1, saturate)\n",
        "  text.length().add(2, saturate)\n",
    );
    let second = mk_build(&directory, &cache, &on);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let (in_order_next, no_pack_next) = mk_chained_counts(&err);
    assert_eq!(no_pack_next, no_pack, "the hits with no pack value left their count: {err}");
    assert!(in_order_next <= in_order, "hits with no pack value were counted as checked in order: {err}");
}

/// The verify line's count of hits whose unchained key was made again,
/// and of the hits that had one from the pack.
fn mk_pack_compared(output: &Output) -> (usize, usize) {
    let line = mk_verify_line(output).unwrap_or_else(|| panic!("no verify line: {}", text(&output.stderr)));
    let part = line
        .split("; ")
        .find(|p| p.contains("unchained keys from the pack made again"))
        .unwrap_or_else(|| panic!("no pack count: {line}"));
    let words: Vec<&str> = part.split(' ').collect();
    (words[0].parse().unwrap(), words[2].parse().unwrap())
}

/// Under verify, `LSC_MODULE_KEYS_SAMPLE=all`, as the nightly verify build
/// sets it, makes every hit's unchained key again and compares it with the
/// pack's (compared equals hits); unset, one hit in 16 is.
#[test]
fn the_verify_sample_all_compares_every_hits_unchained_key() {
    let directory = scratch("mk-sample-all");
    mk_program(&directory);
    let cache = directory.join("cache");
    let first = mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify")]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    edit(&directory, "main.lsc", "fn main[log]():\n", "fn main[log]():\n  log(\"a\")\n");
    let all =
        mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify"), ("LSC_MODULE_KEYS_SAMPLE", "all")]);
    assert!(all.status.success(), "{}", text(&all.stderr));
    let (compared, hits) = mk_pack_compared(&all);
    assert!(hits > 0, "{}", text(&all.stderr));
    assert_eq!(compared, hits, "{}", text(&all.stderr));
    edit(&directory, "main.lsc", "  log(\"a\")\n", "  log(\"b\")\n");
    let sampled = mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify")]);
    assert!(sampled.status.success(), "{}", text(&sampled.stderr));
    let (compared, hits) = mk_pack_compared(&sampled);
    assert!(compared <= hits, "{}", text(&sampled.stderr));
}

/// `LSC_MODULE_KEYS_SAMPLE` takes `16` or `all`; any other value stops lsc
/// before any work, as every `LSC_*` switch's does, and the build's log
/// says the sample it took.
#[test]
fn the_verify_sample_switch_refuses_another_value_and_says_its_mode() {
    let directory = scratch("mk-sample-refused");
    mk_program(&directory);
    let cache = directory.join("cache");
    let refused =
        mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify"), ("LSC_MODULE_KEYS_SAMPLE", "half")]);
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "{err}");
    assert!(err.contains("LSC_MODULE_KEYS_SAMPLE=half is not a mode"), "{err}");
    for (step, (value, said)) in [("all", "sample all"), ("16", "sample 16")].into_iter().enumerate() {
        // An edit before each build: the sample enters no key, so the same
        // tree would be a whole-build hit and run no check.
        edit(&directory, "main.lsc", "fn main[log]():\n", &format!("fn main[log]():\n  log(\"{step}\")\n"));
        let output =
            mk_build(&directory, &cache, &[("LSC_MODULE_KEYS", "verify"), ("LSC_MODULE_KEYS_SAMPLE", value)]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            mk_lines(&output, "check module keys verify: ").iter().any(|l| l.ends_with(said)),
            "{value}: {}",
            text(&output.stderr)
        );
    }
}

// The per-run closure store (`LSC_CHECK_CLOSURE_STORE`): a test runner's
// private folder that the builds of one run share closure-keyed check
// entries through.

/// Field 22 of `/proc/<pid>/stat`: the process's start time, in clock
/// ticks since boot, read past the command, which may hold spaces.
#[cfg(target_os = "linux")]
fn start_time_of(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let rest = &stat[stat.rfind(')').unwrap() + 2..];
    rest.split(' ').nth(19).unwrap().parse().unwrap()
}

/// This test process as a store's owner: the parent of every lsc it starts.
#[cfg(target_os = "linux")]
fn this_owner() -> (u32, u64) {
    let pid = std::process::id();
    (pid, start_time_of(pid))
}

/// The folder a test's closure stores are made in, as the test runner
/// makes its store with `mkdtemp`: a private folder in the system's
/// temporary folder (sticky, as /tmp is), by its real path, as lsc
/// refuses a store with a folder above it that its group or others may
/// write to and that is not sticky, and one not named by its real path.
/// (The test's own scratch folder may be group-writable under umask 002.)
#[cfg(target_os = "linux")]
fn closure_holder(directory: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let name = directory.file_name().unwrap().to_str().unwrap();
    let holder = std::env::temp_dir().join(format!("lsc-closure-test-{name}"));
    std::fs::create_dir_all(&holder).unwrap();
    std::fs::set_permissions(&holder, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::canonicalize(&holder).unwrap()
}

/// The holder `closure_holder` makes for one test, removed with all its
/// stores (their entries, executables and units) when the test ends, so
/// the system's temporary folder does not grow with each run; a holder
/// left by an earlier process with the same pid, such as one whose test
/// failed, is removed when the test starts, so no stale store, owner
/// record or `closure-off` reaches its builds. A failed test's holder is
/// kept for its reader; a later run with another pid leaves it, so remove
/// it by hand once read.
#[cfg(target_os = "linux")]
struct ClosureHolder(PathBuf);

#[cfg(target_os = "linux")]
impl ClosureHolder {
    fn of(directory: &Path) -> ClosureHolder {
        let name = directory.file_name().unwrap().to_str().unwrap();
        let holder = std::env::temp_dir().join(format!("lsc-closure-test-{name}"));
        remove_closure_holder(&holder);
        ClosureHolder(holder)
    }
}

#[cfg(target_os = "linux")]
impl Drop for ClosureHolder {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            remove_closure_holder(&self.0);
        }
    }
}

/// Remove `holder` and all in it, first giving each folder in it (not a
/// symlink's target) owner rights again, as a test may leave a folder
/// open to others (0777) or closed to its owner.
#[cfg(target_os = "linux")]
fn remove_closure_holder(holder: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fn open_folders(folder: &Path) {
        let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
        if let Ok(entries) = std::fs::read_dir(folder) {
            for entry in entries.flatten() {
                if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                    open_folders(&entry.path());
                }
            }
        }
    }
    match std::fs::symlink_metadata(holder) {
        Ok(meta) if meta.is_dir() => {
            open_folders(holder);
            std::fs::remove_dir_all(holder).unwrap();
        }
        _ => {}
    }
}

/// A closure store as the test runner makes one: a 0700 folder in
/// `closure_holder`'s folder, with an owner record naming `owner` (pid,
/// start time) where given.
#[cfg(target_os = "linux")]
fn closure_store(directory: &Path, name: &str, owner: Option<(u32, u64)>) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let store = closure_holder(directory).join(name);
    std::fs::create_dir_all(&store).unwrap();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o700)).unwrap();
    if let Some((pid, start)) = owner {
        std::fs::write(store.join("owner"), format!("{pid} {start}\n")).unwrap();
    }
    store
}

/// `lsc build` of `source` in cache home `cache-<cache>`, to
/// `out-<cache>/out`, with checker jobs, `store` as its closure store where
/// given and `env` on top. The resident server is off: it is detached, so
/// no store's owner is its ancestor.
#[cfg(target_os = "linux")]
fn store_build_of(
    directory: &Path,
    source: &str,
    cache: &str,
    store: Option<&Path>,
    env: &[(&str, &str)],
) -> Output {
    store_build_args(directory, source, cache, store, env, &[])
}

/// `store_build_of`, with `args` after `build`.
#[cfg(target_os = "linux")]
fn store_build_args(
    directory: &Path,
    source: &str,
    cache: &str,
    store: Option<&Path>,
    env: &[(&str, &str)],
    args: &[&str],
) -> Output {
    std::fs::create_dir_all(directory.join(format!("out-{cache}"))).unwrap();
    let out = format!("out-{cache}/out");
    let mut words = vec!["build"];
    words.extend_from_slice(args);
    words.extend_from_slice(&[source, "-o", &out]);
    store_lsc(directory, &words, cache, store, env)
}

/// lsc with `words` in cache home `cache-<cache>`, with checker jobs,
/// `store` as its closure store where given and `env` on top, as
/// `store_build_args` builds.
#[cfg(target_os = "linux")]
fn store_lsc(
    directory: &Path,
    words: &[&str],
    cache: &str,
    store: Option<&Path>,
    env: &[(&str, &str)],
) -> Output {
    let mut command = lsc_command();
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join(format!("cache-{cache}")))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_DIGEST_RECORD", "off")
        .env("LSC_CHECK_RELOCATE", "on")
        .env("LSC_CHECK_JOBS", "4")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LINK_CODECS")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_CHECK_END_KEPT")
        .env_remove("LSC_CHECK_DECL_KEYS")
        .env_remove("LSC_CHECK_FILE_GROUPS")
        .env_remove("LSC_CHECK_CODEC_UNIT")
        .env_remove("LSC_CHECK_RUN_MAX")
        .env_remove("LSC_TEST_CHECK_GROUP_FLOOR")
        .env_remove("LSC_TEST_CHECK_VERIFY")
        .env_remove("LSC_CHECK_DIGEST_REUSE")
        .env_remove("LSC_CHECK_DIGEST_ACROSS")
        .env_remove("LSC_CHECK_REPLAY")
        .env_remove("LSC_TEST_CHECK_DRAW")
        .env_remove("LSC_CHECK_ACROSS")
        .env_remove("LSC_CHECK_CLOSURE_STORE")
        .env_remove("LSC_CHECK_CLOSURE_LEAN")
        .env_remove("LSC_CHECK_MERGE_DECODE")
        .env_remove("LSC_CHECK_CLOSURE_SAMPLE")
        .env_remove("LSC_TEST_CHECK_FRESH_MS")
        .env_remove("LSC_TEST_CHECK_CUTOFF_MS")
        .env_remove("LSC_MODULE_KEYS")
        .env_remove("LSC_TEST_CLOSURE_HOST_OFF")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_LOWER_TAINTED_KEYS")
        .env_remove("LSC_FREE_OFF_PATH")
        .env_remove("LSC_LINK_CACHE")
        .env_remove("LSC_LINK_ACROSS")
        .env_remove("LSC_CODEC_WALK_ACROSS")
        .env("LSC_CPU_WORKERS", CHECK_CPU_WORKERS);
    if let Some(store) = store {
        command.env("LSC_CHECK_CLOSURE_STORE", store);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    command.args(words);
    output_of(&mut command)
}

#[cfg(target_os = "linux")]
fn store_build(directory: &Path, cache: &str, store: Option<&Path>, env: &[(&str, &str)]) -> Output {
    store_build_of(directory, "main.lsc", cache, store, env)
}

/// The `closure store not used` lines a build printed.
#[cfg(target_os = "linux")]
fn closure_refusals(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter(|line| line.starts_with("lsc build: closure store not used: "))
        .map(str::to_string)
        .collect()
}

/// The cache entries in folder `dir` whose meta file's first line is
/// `version` ("lsc2-build-cache 1" for executables, "lsc2-units-cache 2"
/// for the runtime units).
#[cfg(target_os = "linux")]
fn entries_of_version(dir: &Path, version: &str) -> Vec<PathBuf> {
    let Ok(listed) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some(version)
        })
        .collect();
    out.sort();
    out
}

/// A store is used only while the process its owner record names, at
/// its start time, is alive and one of the lsc's own ancestors, in a
/// private real folder of this account. A symlinked store, one open to
/// its group (0750), one with no owner record, one whose owner has ended
/// (a start time that is not the pid's) and one whose owner is alive but
/// no ancestor (a sibling process, as a seat shell naming another run's
/// store) are each refused with one stderr line, and the build is byte for
/// byte a build without the variable. (Another account's folder, which a
/// test can't make, is check_closure.test.lsc's.)
#[cfg(target_os = "linux")]
#[test]
fn a_closure_store_is_used_only_while_a_live_ancestor_owns_it() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("closure-tie");
    let _holder = ClosureHolder::of(&directory);
    program(&directory);
    let plain = store_build(&directory, "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    assert!(!text(&plain.stderr).contains("closure store"), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let me = this_owner();
    let good = closure_store(&directory, "store-good", Some(me));
    std::os::unix::fs::symlink(&good, directory.join("store-link")).unwrap();
    let open = closure_store(&directory, "store-open", Some(me));
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o750)).unwrap();
    // A live process that is no ancestor of the lsc: this test's other child.
    let mut sibling = Command::new("sleep").arg("120").spawn().unwrap();
    let sibling_owner = (sibling.id(), start_time_of(sibling.id()));
    let cases: Vec<(&str, PathBuf, &str)> = vec![
        ("a symlink", directory.join("store-link"), "is a symlink"),
        ("mode 0750", open, "is not private (mode 0750"),
        ("no owner record", closure_store(&directory, "store-none", None), "/owner cannot be read"),
        (
            "an owner that has ended",
            closure_store(&directory, "store-ended", Some((me.0, me.1 + 1))),
            "has ended",
        ),
        (
            "an owner that is no ancestor",
            closure_store(&directory, "store-sibling", Some(sibling_owner)),
            "is alive but is not an ancestor of this lsc",
        ),
        ("a relative path", PathBuf::from("store-good"), "is not an absolute path"),
    ];
    let mut failed: Vec<String> = Vec::new();
    for (i, (what, store, why)) in cases.iter().enumerate() {
        let cache = format!("refused-{i}");
        let built = store_build(&directory, &cache, Some(store), &[]);
        let err = text(&built.stderr);
        let said = closure_refusals(&built);
        if !built.status.success() {
            failed.push(format!("{what}: failed: {err}"));
        } else if said.len() != 1 || !said[0].contains(why) {
            failed.push(format!("{what}: not one line with {why:?}: {said:?}"));
        } else if std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() != want {
            failed.push(format!("{what}: another binary than without the variable"));
        }
    }
    let _ = sibling.kill();
    let _ = sibling.wait();
    assert!(failed.is_empty(), "{failed:#?}");
    let tied = store_build(&directory, "tied", Some(&good), &[]);
    assert!(tied.status.success(), "{}", text(&tied.stderr));
    assert!(closure_refusals(&tied).is_empty(), "{}", text(&tied.stderr));
    assert_eq!(std::fs::read(directory.join("out-tied/out")).unwrap(), want, "the tied store's binary");
}

/// A build with a store keeps its executable and its units
/// entry in the store's `build` folder alone, never in the cache home,
/// under a key that names the store. So the same store serves it again; a
/// build without a store, in the same cache home, misses it; and a later
/// run's store, with the same owner, misses it too.
#[cfg(target_os = "linux")]
#[test]
fn a_build_with_a_store_keeps_its_executable_and_units_in_the_store_alone() {
    let directory = scratch("closure-exe");
    let _holder = ClosureHolder::of(&directory);
    program(&directory);
    let me = this_owner();
    let first = closure_store(&directory, "store-1", Some(me));
    let home = directory.join("cache-c/lsc/build");
    let says = |output: &Output, line: &str| text(&output.stderr).lines().any(|l| l == line);
    let built = store_build(&directory, "c", Some(&first), &[]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(says(&built, "lsc build: cache miss"), "{}", text(&built.stderr));
    assert!(
        entries_of_version(&home, "lsc2-build-cache 1").is_empty(),
        "the cache home holds its executable"
    );
    assert!(entries_of_version(&home, "lsc2-units-cache 2").is_empty(), "the cache home holds its units");
    assert_eq!(
        entries_of_version(&first.join("build"), "lsc2-build-cache 1").len(),
        1,
        "the store's executable"
    );
    assert!(!entries_of_version(&first.join("build"), "lsc2-units-cache 2").is_empty(), "the store's units");
    let again = store_build(&directory, "c", Some(&first), &[]);
    assert!(says(&again, "lsc build: cache hit"), "the same store: {}", text(&again.stderr));
    let storeless = store_build(&directory, "c", None, &[]);
    assert!(says(&storeless, "lsc build: cache miss"), "without a store: {}", text(&storeless.stderr));
    assert_eq!(entries_of_version(&home, "lsc2-build-cache 1").len(), 1, "the storeless build's executable");
    let second = closure_store(&directory, "store-2", Some(me));
    let later = store_build(&directory, "c", Some(&second), &[]);
    assert!(says(&later, "lsc build: cache miss"), "a later run's store: {}", text(&later.stderr));
    let plain = store_build(&directory, "c", None, &[]);
    assert!(says(&plain, "lsc build: cache hit"), "without a store again: {}", text(&plain.stderr));
    assert_eq!(
        entries_of_version(&home, "lsc2-build-cache 1").len(),
        1,
        "a store build reached the cache home"
    );
}

/// Two programs over one library module m, each root with a function of
/// its own, for the closure store's tests: m's import closure (m alone) is
/// the same in both, and so are the roots' flags.
#[cfg(target_os = "linux")]
fn closure_programs(directory: &Path) {
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn f() -> int:\n  1\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn mine() -> int:\n  5\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(mine(), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import m\n\nfn theirs() -> str:\n  \"other\"\n\nfn main[log]():\n  log(theirs())\n  log(m.s().add(m.f(), saturate))\n",
    )
    .unwrap();
}

/// Whether a build said `line` on standard error.
#[cfg(target_os = "linux")]
fn said(output: &Output, line: &str) -> bool {
    text(&output.stderr).lines().any(|l| l == line)
}

/// Two programs of one run, each in a cache home of its own, share m's
/// check through the run's closure store: the first keeps m's job there
/// under its closure key, and the second, whose own cache holds nothing,
/// merges it, with its recorded reads checked, and builds the bytes a
/// build without any cache builds. A build without the store, in the
/// second's cache home, then reads nothing the closure hit made: m misses
/// there, as nothing kept in a cache home is keyed by a closure hit.
#[cfg(target_os = "linux")]
#[test]
fn two_programs_of_one_run_share_a_module_check_through_the_closure_store() {
    let directory = scratch("closure-two-programs");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(closure_refusals(&first).is_empty(), "{}", text(&first.stderr));
    assert!(
        text(&first.stderr).contains("lsc build: check closure: 0 hits"),
        "the first program's closure line: {}",
        text(&first.stderr)
    );
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert!(
        said(&second, "lsc build: check hit m: its closure job merged"),
        "m's job from main.lsc did not merge in other.lsc: {}",
        text(&second.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the closure hit gave other bytes: {}",
        text(&second.stderr)
    );
    let storeless = store_build_of(&directory, "other.lsc", "two", None, &[]);
    assert!(storeless.status.success(), "{}", text(&storeless.stderr));
    assert!(
        !text(&storeless.stderr).contains("check hit m"),
        "a build without the store hit what the closure hit made: {}",
        text(&storeless.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the storeless build gave other bytes: {}",
        text(&storeless.stderr)
    );
    // Under `verify`, every closure hit is checked again and compared, and
    // none differs.
    let verified =
        store_build_of(&directory, "other.lsc", "three", Some(&store), &[("LSC_CHECK_CACHE", "verify")]);
    assert!(verified.status.success(), "under verify: {}", text(&verified.stderr));
    assert!(!text(&verified.stderr).contains("LSC_CLOSURE_MISMATCH"), "{}", text(&verified.stderr));
}

/// The lines of a build that start with `prefix`.
#[cfg(target_os = "linux")]
fn lines_starting(output: &Output, prefix: &str) -> Vec<String> {
    text(&output.stderr).lines().filter(|line| line.starts_with(prefix)).map(str::to_string).collect()
}

/// A build whose check took a closure hit keeps nothing in its cache home
/// and its lowering keys read no memo; where its cache home holds no run
/// under its G (no G marker), it works out no run's lowering key
/// (lower_cache.lsc, `taintedKeysSkip`): it says so on one line, with its
/// runs and G, looks up and keeps no run (no `lowering cache start`, `G` or
/// `store` line, no key memo line) and builds the bytes of a build with no
/// store. `LSC_LOWER_TAINTED_KEYS=on`, the kill switch, works the keys out
/// as before, and so does `LSC_LOWER_CACHE=verify`, which compares the
/// entries they name; each builds the same bytes. The first program of
/// each run, with no closure hit, works them out too. Each leg is a run of
/// its own, a store and two cache homes, as a later build in a store would
/// take the executable the second program kept there.
#[cfg(target_os = "linux")]
#[test]
fn a_build_after_a_closure_hit_skips_the_lowering_keys() {
    let directory = scratch("closure-tainted-lower-keys");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[("LSC_BUILD_CACHE", "off")]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let skipped = "lsc build: lowering cache keys skipped: ";
    let keyed = "lsc build: lowering cache start ";
    let stored = "lsc build: lowering cache store of ";
    // One run under `env`: main.lsc, then other.lsc, which merges m's
    // closure job; other.lsc's build, its bytes checked.
    let run = |leg: &str, env: &[(&str, &str)]| -> Output {
        let store = closure_store(&directory, &format!("store-{leg}"), Some(this_owner()));
        let first = store_build_of(&directory, "main.lsc", &format!("{leg}-1"), Some(&store), env);
        let err = text(&first.stderr);
        assert!(first.status.success(), "{leg}: {err}");
        assert!(
            lines_starting(&first, skipped).is_empty(),
            "{leg}: the first build has no closure hit: {err}"
        );
        assert_eq!(lines_starting(&first, keyed).len(), 1, "{leg}: {err}");
        let second = store_build_of(&directory, "other.lsc", &format!("{leg}-2"), Some(&store), env);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{leg}: {err}");
        assert!(
            said(&second, "lsc build: check hit m: its closure job merged"),
            "{leg}: no closure hit: {err}"
        );
        assert!(
            std::fs::read(directory.join(format!("out-{leg}-2/out"))).unwrap() == want,
            "{leg}: other bytes than a build with no store: {err}"
        );
        second
    };
    // Under both `LSC_MODULE_KEYS=on` (the non-CI default, using `module_g_mark`)
    // and `LSC_MODULE_KEYS=off` (using `g_mark`), a closure-tainted build whose
    // cache home holds no runs under its G skips the lowering keys.
    for (leg, mk) in [("skip", "on"), ("skip-mkoff", "off")] {
        let second = run(leg, &[("LSC_MODULE_KEYS", mk)]);
        let err = text(&second.stderr);
        let lines = lines_starting(&second, skipped);
        assert_eq!(lines.len(), 1, "{leg}: the skip line: {err}");
        let runs: usize = lines[0][skipped.len()..].split(' ').next().unwrap().parse().unwrap();
        assert!(runs > 0, "{leg}: {err}");
        assert!(
            lines[0].contains(
                " runs lowered afresh, none read or kept, as the build took a closure hit and the cache home holds no run under its G "
            ),
            "{leg}: {err}"
        );
        assert!(lines[0].ends_with(" ms; LSC_LOWER_TAINTED_KEYS=on works the keys out)"), "{leg}: {err}");
        for work in [keyed, stored, "lsc build: lowering key memo ", "lsc build: lowering cache G: "] {
            assert!(
                lines_starting(&second, work).is_empty(),
                "{leg}: the keys were worked out ({work}): {err}"
            );
        }
    }
    for (leg, env) in [("on", ("LSC_LOWER_TAINTED_KEYS", "on")), ("verify", ("LSC_LOWER_CACHE", "verify"))] {
        let second = run(leg, &[env]);
        let err = text(&second.stderr);
        assert!(lines_starting(&second, skipped).is_empty(), "{leg} skipped: {err}");
        assert_eq!(lines_starting(&second, keyed).len(), 1, "{leg} worked out no keys: {err}");
        assert_eq!(lines_starting(&second, stored).len(), 1, "{leg}: {err}");
    }
    // `LSC_MODULE_KEYS=verify` reads by the keys under G and compares the
    // module keys' entries, so it works the keys out too.
    let second = run("module-verify", &[("LSC_MODULE_KEYS", "verify")]);
    let err = text(&second.stderr);
    assert!(lines_starting(&second, skipped).is_empty(), "module-verify skipped: {err}");
    assert_eq!(lines_starting(&second, keyed).len(), 1, "module-verify worked out no keys: {err}");
    let refused =
        store_build_of(&directory, "other.lsc", "refused", None, &[("LSC_LOWER_TAINTED_KEYS", "off")]);
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("LSC_LOWER_TAINTED_KEYS=off is not a mode"),
        "{}",
        text(&refused.stderr)
    );
}

/// How many runs a build's lowering cache kept, from its `lowering cache
/// start` line (`<kept> of <runs> runs kept`), or None without one.
#[cfg(target_os = "linux")]
fn lowering_kept(output: &Output) -> Option<usize> {
    let line = lines_starting(output, "lsc build: lowering cache start ").into_iter().next()?;
    let before = &line[..line.find(" runs kept (")?];
    let words: Vec<&str> = before.rsplit(' ').take(3).collect();
    words.get(2)?.parse().ok()
}

/// The edit sequence of the tests below, in a scratch folder `name` of its
/// own: other.lsc built with no store, under `first` and `env`, keeps its
/// runs in its home; m is edited (f's body alone); main.lsc, in a home of
/// its own, keeps m's new check in the run's store; other.lsc again in its
/// home, under `env`, merges m's closure job, so it is tainted, and builds
/// the bytes of a build with no cache. Gives the first build and the last.
#[cfg(target_os = "linux")]
fn tainted_edit_sequence(name: &str, first: &[(&str, &str)], env: &[(&str, &str)]) -> (Output, Output) {
    let directory = scratch(name);
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let first_env: Vec<(&str, &str)> = env.iter().chain(first.iter()).copied().collect();
    let before = store_build_of(&directory, "other.lsc", "edit-2", None, &first_env);
    assert!(before.status.success(), "{name}: {}", text(&before.stderr));
    // m's edit: f's body alone.
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn f() -> int:\n  3\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n",
    )
    .unwrap();
    let plain_env: Vec<(&str, &str)> = env.iter().copied().chain([("LSC_BUILD_CACHE", "off")]).collect();
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &plain_env);
    assert!(plain.status.success(), "{name}: {}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store-edit", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "edit-1", Some(&store), env);
    assert!(first.status.success(), "{name}: {}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "edit-2", Some(&store), env);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{name}: {err}");
    assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{name}: no closure hit: {err}");
    assert!(
        std::fs::read(directory.join("out-edit-2/out")).unwrap() == want,
        "{name}: other bytes than a build with no cache: {err}"
    );
    (before, second)
}

/// A closure-tainted build whose cache home holds runs under its G still
/// works out its keys and takes those runs (lower_cache.lsc,
/// `taintedKeysSkip`, `lowerGMarkKeep`), as an edit does
/// (`tainted_edit_sequence`): the last build finds G's marker, keys every
/// run and keeps the runs m's edit left as they were, as many as the same
/// sequence keeps under `LSC_LOWER_TAINTED_KEYS=on`, which works every key
/// out: the skip loses no hit.
#[cfg(target_os = "linux")]
#[test]
fn a_build_after_a_closure_hit_with_runs_under_its_g_keys_them() {
    let skipped = "lsc build: lowering cache keys skipped: ";
    let marked = "lsc build: lowering cache keys after a closure hit: the cache home holds runs under G ";
    let (before, second) =
        tainted_edit_sequence("closure-tainted-lower-keys-kept", &[], &[("LSC_MODULE_KEYS", "on")]);
    let err = text(&before.stderr);
    assert!(lines_starting(&before, skipped).is_empty(), "{err}");
    assert!(lines_starting(&before, marked).is_empty(), "{err}");
    assert!(lowering_kept(&before).is_some(), "the first build keyed no run: {err}");
    let err = text(&second.stderr);
    assert!(lines_starting(&second, skipped).is_empty(), "the keys were skipped: {err}");
    assert_eq!(lines_starting(&second, marked).len(), 1, "G's marker: {err}");
    let kept = lowering_kept(&second).expect("no lowering cache start line");
    assert!(kept > 0, "no run kept: {err}");
    let (_, on) = tainted_edit_sequence(
        "closure-tainted-lower-keys-kept-on",
        &[],
        &[("LSC_MODULE_KEYS", "on"), ("LSC_LOWER_TAINTED_KEYS", "on")],
    );
    let on_err = text(&on.stderr);
    assert!(lines_starting(&on, skipped).is_empty(), "on skipped: {on_err}");
    assert!(lines_starting(&on, marked).is_empty(), "on looked G's marker up: {on_err}");
    assert_eq!(
        lowering_kept(&on),
        Some(kept),
        "the skip's build kept other runs than on's: {err}\n----\n{on_err}"
    );
}

/// Under `LSC_MODULE_KEYS=on`, a run with no module key of its own (here
/// every run, under `LSC_LOWER_RELOCATE=off`) is read and stored by its key
/// under G (lower_cache.lsc, `RunKeys.module_fallbacks`), so such a build
/// keeps G's marker too: a later closure-tainted build with module keys
/// off finds it, keys its runs and keeps them, where with no marker it
/// would skip them all.
///
/// `LSC_LOWER_FORMS` is off here: under `LSC_LOWER_RELOCATE=off` a build
/// that merges a lowering hit can't place the hit's kept form facts, so
/// the default in LightScript's CI (`verify`, lower_forms.lsc,
/// `lowerFormsModeOf`) fails it ("merged functions had no kept facts the
/// merge could place"), with or without a closure hit or module keys.
#[cfg(target_os = "linux")]
#[test]
fn a_module_keyed_build_keeps_g_marker_for_its_runs_on_g_keys() {
    let skipped = "lsc build: lowering cache keys skipped: ";
    let marked = "lsc build: lowering cache keys after a closure hit: the cache home holds runs under G ";
    let (before, second) = tainted_edit_sequence(
        "closure-tainted-lower-keys-module",
        &[("LSC_MODULE_KEYS", "on")],
        &[("LSC_MODULE_KEYS", "off"), ("LSC_LOWER_RELOCATE", "off"), ("LSC_LOWER_FORMS", "off")],
    );
    let err = text(&before.stderr);
    let modes = lines_starting(&before, "lsc build: lowering module keys mode on: ");
    assert_eq!(modes.len(), 1, "{err}");
    assert!(modes[0].ends_with(" runs on today's key"), "{err}");
    assert!(!modes[0].contains(", 0 runs on today's key"), "no run fell back to its key under G: {err}");
    let err = text(&second.stderr);
    assert!(lines_starting(&second, skipped).is_empty(), "the keys were skipped: {err}");
    assert_eq!(lines_starting(&second, marked).len(), 1, "G's marker: {err}");
    let kept = lowering_kept(&second).expect("no lowering cache start line");
    assert!(kept > 0, "no run kept: {err}");
}

/// Meta files, each with its modification time.
#[cfg(target_os = "linux")]
type MetaTimes = Vec<(PathBuf, std::time::SystemTime)>;

/// The lowering entries in cache home `dir` (`entries_under`): G's markers'
/// meta files and the runs', each with its modification time.
#[cfg(target_os = "linux")]
fn lowering_metas(dir: &Path) -> (MetaTimes, MetaTimes) {
    let mut marks = Vec::new();
    let mut runs = Vec::new();
    for (path, version) in entries_under(dir) {
        let meta = path.with_extension("meta");
        let time = std::fs::metadata(&meta).unwrap().modified().unwrap();
        match version.as_str() {
            "lsc2-lower-g-marker 1" => marks.push((meta, time)),
            "lsc2-lower-cache 1" => runs.push((meta, time)),
            _ => {}
        }
    }
    (marks, runs)
}

/// What the "no marker, no run under G" half of the skip's soundness rests
/// on (lower_cache.lsc, `lowerGMarkKeep`; units_cache.lsc, the prune's keep
/// list): G's marker is renewed no earlier than any run under it is
/// stored or renewed, so the prune, which removes the entries renewed
/// least lately first, never removes it while it keeps such a run; and
/// the prune keeps the marker with the build's runs.
/// 1. A build that stores runs renews the marker after its last store.
/// 2. A build that reads runs renews the marker whatever the renew window
///    (`LSC_CACHE_RENEW_AFTER`, 600 s): with the marker 5 minutes old and
///    the runs 15, so a hit renews the runs and the window would leave the
///    marker, it is still no older than any run.
/// 3. A build under `LSC_BUILD_CACHE_MAX_BYTES=1` with every hit renewed
///    (`LSC_CACHE_RENEW_AFTER=0`, so the window keeps nothing) prunes all
///    but what it names, and keeps its runs and the marker.
///
/// Each build is of other.lsc, with no store and m edited before it, so
/// it lowers.
#[cfg(target_os = "linux")]
#[test]
fn a_g_marker_is_renewed_after_its_runs_and_the_prune_keeps_it() {
    let directory = scratch("lower-g-marker-times");
    closure_programs(&directory);
    let home = directory.join("cache-mark");
    let edit_m = |value: &str| {
        std::fs::write(
            directory.join("m/m.lsc"),
            format!(
                "pub fn f() -> int:\n  {value}\n\npub fn s() -> int:\n  [2].map(x => x.add(1, saturate)).length()\n"
            ),
        )
        .unwrap();
    };
    let latest = |runs: &[(PathBuf, std::time::SystemTime)]| runs.iter().map(|(_, t)| *t).max().unwrap();
    // 1.
    let stored = store_build_of(&directory, "other.lsc", "mark", None, &[("LSC_CACHE_RENEW_AFTER", "600")]);
    let err = text(&stored.stderr);
    assert!(stored.status.success(), "{err}");
    let (marks, runs) = lowering_metas(&home);
    assert_eq!(marks.len(), 1, "G's markers: {err}");
    assert!(!runs.is_empty(), "no run stored: {err}");
    assert!(
        marks[0].1 >= latest(&runs),
        "the marker is older than a run the build stored after it: {:?} < {:?}",
        marks[0].1,
        latest(&runs)
    );
    // 2.
    let now = std::time::SystemTime::now();
    let set_time = |path: &Path, ago: u64| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(now - std::time::Duration::from_secs(ago))
            .unwrap();
    };
    set_time(&marks[0].0, 300);
    for (meta, _) in &runs {
        set_time(meta, 900);
    }
    edit_m("3");
    let read = store_build_of(&directory, "other.lsc", "mark", None, &[("LSC_CACHE_RENEW_AFTER", "600")]);
    let err = text(&read.stderr);
    assert!(read.status.success(), "{err}");
    assert!(lowering_kept(&read).unwrap_or(0) > 0, "the build read no run: {err}");
    let (marks, runs) = lowering_metas(&home);
    assert_eq!(marks.len(), 1, "G's markers: {err}");
    assert!(
        marks[0].1 >= latest(&runs),
        "a build that read runs left the marker older than them: {:?} < {:?}: {err}",
        marks[0].1,
        latest(&runs)
    );
    // 3.
    edit_m("4");
    let pruned = store_build_of(
        &directory,
        "other.lsc",
        "mark",
        None,
        &[("LSC_CACHE_RENEW_AFTER", "0"), ("LSC_BUILD_CACHE_MAX_BYTES", "1")],
    );
    let err = text(&pruned.stderr);
    assert!(pruned.status.success(), "{err}");
    assert!(lowering_kept(&pruned).unwrap_or(0) > 0, "the build read no run: {err}");
    let (marks, runs) = lowering_metas(&home);
    assert!(!runs.is_empty(), "the prune kept no run: {err}");
    assert_eq!(marks.len(), 1, "the prune kept runs under G but not its marker: {err}");
}

/// Three programs over m, whose check narrows a value with an `or` of two
/// `is` tests to `IoError | http.HttpError`, a type its job holds nowhere
/// once made. main.lsc's and again.lsc's roots each take that union in a
/// signature, so their loop's start holds it, and m's job there finds it
/// (`Env.intern`) and makes no type; other.lsc's start lacks it, so m's
/// check there makes it. m's job that main.lsc kept is no job for
/// other.lsc: its entry names the type it found (check_closure.lsc,
/// `checkClosureStartOf`), which other.lsc's start lacks, so it is not
/// read there and m is checked afresh, and under `verify` nothing differs
/// (before, it merged and differed: LSC_CLOSURE_MISMATCH). again.lsc,
/// whose start holds the type, merges
/// it. Each builds the bytes a build without the store builds.
#[cfg(target_os = "linux")]
#[test]
fn a_type_one_start_held_is_no_closure_hit_where_another_start_lacks_it() {
    let directory = scratch("closure-found-type");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "import lsc/http\n\npub fn s(conn: http.Conn, req: http.Request) -> int:\n  written <= http.writeRequest(conn, req)\n  if written is http.HttpError or written is IoError: return 1\n  0\n",
    )
    .unwrap();
    let held = "import lsc/http\nimport m\n\nfn shown(failed: IoError | http.HttpError) -> int:\n  if failed is IoError: return 1\n  2\n\nfn main[log]():\n  log(1)\n";
    std::fs::write(directory.join("main.lsc"), held).unwrap();
    std::fs::write(directory.join("again.lsc"), held.replace("log(1)", "log(3)")).unwrap();
    std::fs::write(directory.join("other.lsc"), "import m\n\nfn main[log]():\n  log(2)\n").unwrap();
    let groups = ("LSC_CHECK_FILE_GROUPS", "on");
    let verify = ("LSC_CHECK_CACHE", "verify");
    let mut want = Vec::new();
    for source in ["other.lsc", "again.lsc"] {
        let plain = store_build_of(&directory, source, &format!("plain-{source}"), None, &[groups]);
        assert!(plain.status.success(), "{source}: {}", text(&plain.stderr));
        want.push(std::fs::read(directory.join(format!("out-plain-{source}/out"))).unwrap());
    }
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[groups]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(closure_refusals(&first).is_empty(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[groups, verify]);
    let err = text(&second.stderr);
    assert!(
        !err.contains("LSC_CLOSURE_MISMATCH"),
        "m's job merged where its start lacked a type it found: {err}"
    );
    assert!(second.status.success(), "{err}");
    assert!(err.contains("lsc build: check closure job of m not read here: no start type"), "{err}");
    assert!(err.contains(", a type it found"), "the refusal names the type m's job found: {err}");
    assert!(!err.contains("check hit m"), "{err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want[0], "other bytes: {err}");
    let third = store_build_of(&directory, "again.lsc", "three", Some(&store), &[groups, verify]);
    let err = text(&third.stderr);
    assert!(third.status.success(), "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(said(&third, "lsc build: check hit m: its closure job merged"), "{err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want[1], "other bytes: {err}");
}

/// The programs of
/// `a_type_one_start_held_is_no_closure_hit_where_another_start_lacks_it`
/// the other way round: m's job that other.lsc kept made the union, as its
/// start lacked it, and main.lsc's start holds it, so a check of m there
/// finds it and makes no type. The merge reads the job's new types by
/// their keys (check_state.lsc, `csTakeTypes`): the union's key is the
/// start's, so it maps to the start's type and adds none, as the check
/// there would. So m's job merges, under `verify` it compares equal (no
/// LSC_CLOSURE_MISMATCH), and main.lsc builds the bytes a build without
/// the store builds.
#[cfg(target_os = "linux")]
#[test]
fn a_type_one_job_made_is_no_closure_mismatch_where_another_start_holds_it() {
    let directory = scratch("closure-made-type");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "import lsc/http\n\npub fn s(conn: http.Conn, req: http.Request) -> int:\n  written <= http.writeRequest(conn, req)\n  if written is http.HttpError or written is IoError: return 1\n  0\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/http\nimport m\n\nfn shown(failed: IoError | http.HttpError) -> int:\n  if failed is IoError: return 1\n  2\n\nfn main[log]():\n  log(1)\n",
    )
    .unwrap();
    std::fs::write(directory.join("other.lsc"), "import m\n\nfn main[log]():\n  log(2)\n").unwrap();
    let groups = ("LSC_CHECK_FILE_GROUPS", "on");
    let verify = ("LSC_CHECK_CACHE", "verify");
    let plain = store_build_of(&directory, "main.lsc", "plain", None, &[groups]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "other.lsc", "one", Some(&store), &[groups]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(closure_refusals(&first).is_empty(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "main.lsc", "two", Some(&store), &[groups, verify]);
    let err = text(&second.stderr);
    assert!(
        !err.contains("LSC_CLOSURE_MISMATCH"),
        "m's job merged where its start held a type the job made: {err}"
    );
    assert!(second.status.success(), "{err}");
    assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
}

/// Every interface table unconditionally carries its two concrete-type marker
/// entries (lower_interfaces.lsc, `entryCount`), so `x is Sq` on a type
/// parameter does not depend on any whole-program `looks_inside` or
/// `Env.casts` flag. other.lsc writes no `as` and declares no interface, while
/// main.lsc writes `as Text` outside m: m's closure job from other.lsc still
/// hits and merges for main.lsc under `verify` with no LSC_CLOSURE_MISMATCH,
/// `x is Sq` looks inside the `Text`, and main.lsc builds the same bytes a
/// build without the store builds.
#[cfg(target_os = "linux")]
#[test]
fn a_job_with_a_generic_type_test_is_a_closure_hit_where_the_program_holds_interface_values() {
    let directory = scratch("closure-looks-inside");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub struct Sq:\n  n: int\n\n  fn text(self) -> str:\n    \"sq\"\n\npub fn isSq<T>(x: T) -> bool:\n  x is Sq\n",
    )
    .unwrap();
    std::fs::write(directory.join("other.lsc"), "import m\n\nfn main[log]():\n  log(m.isSq(3))\n").unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn main[log]():\n  log(m.isSq(m.Sq(n: 1) as Text))\n  log(m.isSq(3))\n",
    )
    .unwrap();
    let groups = ("LSC_CHECK_FILE_GROUPS", "on");
    let verify = ("LSC_CHECK_CACHE", "verify");
    let plain = store_build_of(&directory, "main.lsc", "plain", None, &[groups]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "other.lsc", "one", Some(&store), &[groups]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "main.lsc", "two", Some(&store), &[groups, verify]);
    let err = text(&second.stderr);
    assert!(
        !err.contains("LSC_CLOSURE_MISMATCH"),
        "m's job mismatched where the program holds interface values: {err}"
    );
    assert!(second.status.success(), "{err}");
    let ran = output_of(&mut Command::new(directory.join("out-two/out")));
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "true\nfalse\n", "`x is Sq` did not look inside the `Text`: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{err}");
}

/// A unit's declaration holds in the whole program, and a product's type
/// shows the one unit that names it (docs/m27-units.md, items 4 and 10).
/// m's closure is the same in both programs, but `a / b` is an
/// `int<MibPerS>` in main.lsc, which declares `unit MibPerS = mib / s`,
/// and an `int<Rate>` in other.lsc, which declares `unit Rate = mib / s`,
/// so m's check differs between them and its text says `2 MibPerS` or
/// `2 Rate`. m has two such functions, as the loop's last function is
/// checked on its own, outside any run the store keeps (check_cache.lsc,
/// `checkRuns`). m's job from main.lsc is no job for other.lsc: its closure
/// key holds the program's units (check_closure.lsc, `checkClosureFacts`),
/// so other.lsc looks m up, misses and checks it afresh, under `verify`
/// with no LSC_CLOSURE_MISMATCH, and builds the bytes a build without the
/// store builds. A second main.lsc, in a cache home of its own, merges
/// the job, so it was kept and only the units keep other.lsc off it.
#[cfg(target_os = "linux")]
#[test]
fn a_job_whose_product_one_unit_names_is_no_closure_hit_where_another_unit_names_it() {
    let directory = scratch("closure-units");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub fn rate(a: int<mib> in 0..1000, b: int<s> in 1..100) -> str:\n  f'${a / b}'\n\npub fn twice(a: int<mib> in 0..1000, b: int<s> in 1..100) -> str:\n  f'${a / b} ${a / b}'\n",
    )
    .unwrap();
    let calls = "  log(m.rate(4_mib, 2_s))\n  log(m.twice(4_mib, 2_s))\n";
    let program = |unit: &str| format!("import m\n\nunit {unit} = mib / s\n\nfn main[log]():\n{calls}");
    std::fs::write(directory.join("main.lsc"), program("MibPerS")).unwrap();
    std::fs::write(directory.join("other.lsc"), program("Rate")).unwrap();
    let groups = ("LSC_CHECK_FILE_GROUPS", "on");
    let verify = ("LSC_CHECK_CACHE", "verify");
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[groups]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[groups]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let ran = output_of(&mut Command::new(directory.join("out-one/out")));
    assert_eq!(text(&ran.stdout), "2 MibPerS\n2 MibPerS 2 MibPerS\n", "{}", text(&ran.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[groups, verify]);
    let err = text(&second.stderr);
    assert!(
        !err.contains("LSC_CLOSURE_MISMATCH"),
        "m's job merged where another unit names its product: {err}"
    );
    assert!(second.status.success(), "{err}");
    let ran = output_of(&mut Command::new(directory.join("out-two/out")));
    assert_eq!(
        text(&ran.stdout),
        "2 Rate\n2 Rate 2 Rate\n",
        "m's job from main.lsc stood for other.lsc's: {err}"
    );
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    assert!(said(&second, "lsc build: check closure miss m"), "other.lsc did not look m up: {err}");
    assert!(!said(&second, "lsc build: check hit m: its closure job merged"), "{err}");
    let third = store_build_of(&directory, "main.lsc", "three", Some(&store), &[groups, verify]);
    let again = text(&third.stderr);
    assert!(third.status.success(), "{again}");
    assert!(
        said(&third, "lsc build: check hit m: its closure job merged"),
        "main.lsc's job for m was not kept: {again}"
    );
}

/// The top-level function `name` of `source`, its lines after `fn name(`
/// up to the next top-level line, each without its `//` comment.
fn lsc_function_body(source: &str, name: &str) -> String {
    let head = format!("fn {name}(");
    let mut lines = source.lines().skip_while(|line| !line.starts_with(&head));
    assert!(lines.next().is_some(), "no fn {name}");
    let mut out = String::new();
    for line in lines {
        if !line.is_empty() && !line.starts_with(' ') && !line.starts_with(')') {
            break;
        }
        out.push_str(line.split("//").next().unwrap_or(""));
        out.push('\n');
    }
    out
}

/// Each `env.x`, `program.x` and `start.x` that `text` reads, as written,
/// and `envValues(program)` as `program.env_values`, the field it works out.
fn start_fields_read(text: &str) -> std::collections::BTreeSet<String> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = std::collections::BTreeSet::new();
    for owner in ["env.", "program.", "start."] {
        for (at, _) in text.match_indices(owner) {
            if text[..at].chars().next_back().is_some_and(ident) {
                continue;
            }
            let field: String = text[at + owner.len()..].chars().take_while(|&c| ident(c)).collect();
            if !field.is_empty() {
                out.insert(format!("{owner}{field}"));
            }
        }
    }
    if text.contains("envValues(program)") {
        out.insert("program.env_values".to_string());
    }
    out
}

/// A closure hit stands for a fresh check only where every part of the
/// start a job may read is either in its closure key or checked when the
/// entry is read. D(first) holds the whole start; the closure key holds
/// the program's facts (check_closure.lsc, `checkClosureFacts`), and
/// check_closure.lsc's exemption list says, for each other field D(first)
/// holds, what stands for it. A field that D(first)'s builders (`csPutEnv`,
/// `csPutTyperWith`, `csFixed`, `checkFirstPart`) read directly, or through
/// `envValues(program)`, and that is neither a fact nor an exemption fails
/// here, as the interface bit and the units once were missing. Reads inside
/// other helpers or through a local alias are not seen, and the typer's
/// tables are one exemption, `start.typer`.
#[test]
fn every_start_part_d_first_holds_is_a_closure_fact_or_exempt() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    let state = read("check_state.lsc");
    let cache = read("check_cache.lsc");
    let closure = read("check_closure.lsc");
    let mut held = start_fields_read(&lsc_function_body(&state, "csPutEnv"));
    held.extend(start_fields_read(&lsc_function_body(&state, "csPutTyperWith")));
    held.extend(start_fields_read(&lsc_function_body(&cache, "csFixed")));
    held.extend(start_fields_read(&lsc_function_body(&cache, "checkFirstPart")));
    let facts = start_fields_read(&lsc_function_body(&closure, "checkClosureFacts"));
    let list = closure
        .split("// closure exemptions begin\n")
        .nth(1)
        .and_then(|rest| rest.split("// closure exemptions end").next())
        .expect("check_closure.lsc's closure exemptions");
    let mut exempt = std::collections::BTreeSet::new();
    for line in list.lines() {
        let line = line.trim_start_matches("//").trim();
        let (name, why) = line.split_once(':').unwrap_or((line, ""));
        assert!(!why.trim().is_empty(), "exemption {name} says not why");
        assert!(exempt.insert(name.trim().to_string()), "exemption {name} twice");
    }
    let missing: Vec<_> = held.iter().filter(|f| !facts.contains(*f) && !exempt.contains(*f)).collect();
    assert!(
        missing.is_empty(),
        "D(first) holds {missing:?}, which is neither a closure fact (`checkClosureFacts`) nor in check_closure.lsc's closure exemptions"
    );
    let stale: Vec<_> = exempt.iter().filter(|f| !held.contains(*f)).collect();
    assert!(stale.is_empty(), "exemptions D(first) no longer holds: {stale:?}");
    let both: Vec<_> = exempt.iter().filter(|f| facts.contains(*f)).collect();
    assert!(both.is_empty(), "exemptions that are closure facts too: {both:?}");
    assert!(facts.contains("env.measures"), "the closure facts lost env.measures");
}

/// Two test programs (`test_*.lsc` roots) of one run share m's check
/// through the closure store, as two programs do: a prod build lists its
/// root's test files (`prod_test_files`), whose names differ between the
/// two, and only the root's own runs may key by them, never m's.
#[cfg(target_os = "linux")]
#[test]
fn two_test_programs_of_one_run_share_a_module_check_through_the_closure_store() {
    let directory = scratch("closure-two-test-programs");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    std::fs::rename(directory.join("main.lsc"), directory.join("test_main.lsc")).unwrap();
    std::fs::rename(directory.join("other.lsc"), directory.join("test_other.lsc")).unwrap();
    let plain = store_build_of(&directory, "test_other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "test_main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "test_other.lsc", "two", Some(&store), &[]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert!(
        said(&second, "lsc build: check hit m: its closure job merged"),
        "m's job from test_main.lsc did not merge in test_other.lsc: {}",
        text(&second.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the closure hit gave other bytes: {}",
        text(&second.stderr)
    );
}

/// A library's closure job that changes a field of a binding in place
/// (`now b.items.push(...)`, which notes the binding's type by the
/// receiver's node) merges in a second program whose root is of another
/// size. The entry holds that type as a type; were it also taken for a node
/// of another module's, its small id would fall among the first program's
/// root nodes, which the second program has at another size, and the job
/// would not be read there.
#[cfg(target_os = "linux")]
#[test]
fn a_library_job_that_changes_a_field_in_place_merges_under_a_root_of_another_size() {
    let directory = scratch("closure-place-receiver");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("m")).unwrap();
    // `one` comes after `grow`: the program's last function in the check's
    // order is checked on its own, in no job, so `grow` would be in none.
    std::fs::write(
        directory.join("m/m.lsc"),
        "struct Bag:\n  items: List<int>\n\npub fn grow(n: int) -> int:\n  mut b = Bag(items: [])\n  \
         now b.items.push(n)\n  now b.items.push(n.add(1, saturate))\n  b.items.length()\n\npub fn one() -> int:\n  \
         1\n",
    )
    .unwrap();
    // A root with far more nodes than the program has types, so that every
    // type id is the id of one of its nodes.
    let numbers: Vec<String> = (0..4000).map(|i| i.to_string()).collect();
    std::fs::write(
        directory.join("main.lsc"),
        format!(
            "import m\n\nfn many() -> List<int>:\n  [{}]\n\nfn main[log]():\n  \
             log(m.grow(many().length()))\n",
            numbers.join(", ")
        ),
    )
    .unwrap();
    std::fs::write(directory.join("other.lsc"), "import m\n\nfn main[log]():\n  log(m.grow(2))\n").unwrap();
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(closure_refusals(&first).is_empty(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert!(
        said(&second, "lsc build: check hit m: its closure job merged"),
        "m's job from main.lsc did not merge in other.lsc: {}",
        text(&second.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the closure hit gave other bytes: {}",
        text(&second.stderr)
    );
    let verified =
        store_build_of(&directory, "other.lsc", "three", Some(&store), &[("LSC_CHECK_CACHE", "verify")]);
    assert!(verified.status.success(), "under verify: {}", text(&verified.stderr));
    assert!(!text(&verified.stderr).contains("LSC_CLOSURE_MISMATCH"), "{}", text(&verified.stderr));
    // The kill switch counts those types as nodes again: m's job is kept,
    // and not read under the other root.
    let off = [("LSC_CHECK_PLACE_TYPES", "off")];
    let off_store = closure_store(&directory, "store-off", Some(this_owner()));
    let first_off = store_build_of(&directory, "main.lsc", "off-one", Some(&off_store), &off);
    assert!(first_off.status.success(), "{}", text(&first_off.stderr));
    let second_off = store_build_of(&directory, "other.lsc", "off-two", Some(&off_store), &off);
    assert!(second_off.status.success(), "{}", text(&second_off.stderr));
    assert!(
        !said(&second_off, "lsc build: check hit m: its closure job merged"),
        "m's job merged under LSC_CHECK_PLACE_TYPES=off: {}",
        text(&second_off.stderr)
    );
    assert!(
        text(&second_off.stderr).contains("lsc build: check closure job of m not read here"),
        "m's job under LSC_CHECK_PLACE_TYPES=off: {}",
        text(&second_off.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-off-two/out")).unwrap() == want,
        "LSC_CHECK_PLACE_TYPES=off gave other bytes: {}",
        text(&second_off.stderr)
    );
    // Nor does an off build read the store the on builds filled: it takes
    // no executable kept there, which on's check hits could have built,
    // and the switch is in every closure key (`checkKeyIdentity`).
    let off_on = store_build_of(&directory, "other.lsc", "off-on-store", Some(&store), &off);
    assert!(off_on.status.success(), "{}", text(&off_on.stderr));
    assert!(
        said(&off_on, "lsc build: executables not used: LSC_CHECK_PLACE_TYPES=off"),
        "an off build looked kept executables up: {}",
        text(&off_on.stderr)
    );
    assert!(
        !said(&off_on, "lsc build: cache hit"),
        "an off build took an executable kept under on: {}",
        text(&off_on.stderr)
    );
    assert!(
        text(&off_on.stderr).lines().any(|line| line.starts_with("lsc build: check closure: 0 hits,")),
        "an off build took a hit from a store kept under on: {}",
        text(&off_on.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-off-on-store/out")).unwrap() == want,
        "LSC_CHECK_PLACE_TYPES=off on the on store gave other bytes: {}",
        text(&off_on.stderr)
    );
}

/// The same library in one program with no closure store: its root is
/// edited so that the root's slot changes size, and the build after it, in
/// the same cache home, reads m's kept check there (`check hit m`). The
/// types it notes at a field changed in place are the same types in both
/// builds, as the kept check's key holds the program's types; under
/// `LSC_CHECK_CACHE=verify` the build finds no difference, and the bytes
/// are a fresh build's. Under `LSC_CHECK_PLACE_TYPES=off` those types count
/// as nodes in the root's slot again, so m's kept check is not read after
/// the root changes size, and the bytes are still a fresh build's. An off
/// build in the home on builds filled reads none of their kept checks
/// (the switch is in every check key, `checkKeyIdentity`) and takes no
/// kept executable.
#[cfg(target_os = "linux")]
#[test]
fn a_library_kept_job_that_changes_a_field_in_place_is_read_after_the_root_changes_size() {
    let directory = scratch("place-receiver-home");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "struct Bag:\n  items: List<int>\n\npub fn grow(n: int) -> int:\n  mut b = Bag(items: [])\n  \
         now b.items.push(n)\n  now b.items.push(n.add(1, saturate))\n  b.items.length()\n\npub fn one() -> int:\n  \
         1\n",
    )
    .unwrap();
    let root = |count: usize| {
        let numbers: Vec<String> = (0..count).map(|i| i.to_string()).collect();
        format!(
            "import m\n\nfn many() -> List<int>:\n  [{}]\n\nfn main[log]():\n  log(m.grow(many().length()))\n",
            numbers.join(", ")
        )
    };
    let verify = ("LSC_CHECK_CACHE", "verify");
    let off = ("LSC_CHECK_PLACE_TYPES", "off");
    let ways = [
        ("home", vec![], vec![], true),
        ("home-verify", vec![], vec![verify], true),
        ("home-off", vec![off], vec![off], false),
        ("home-off-verify", vec![off], vec![off, verify], false),
        ("home-on-then-off", vec![], vec![off], false),
    ];
    for (cache, first_env, second_env, hit) in ways {
        std::fs::write(directory.join("main.lsc"), root(4000)).unwrap();
        let before = store_build_of(&directory, "main.lsc", cache, None, &first_env);
        assert!(before.status.success(), "{cache}: {}", text(&before.stderr));
        std::fs::write(directory.join("main.lsc"), root(2000)).unwrap();
        let after = store_build_of(&directory, "main.lsc", cache, None, &second_env);
        assert!(after.status.success(), "{cache}: {}", text(&after.stderr));
        let lines = text(&after.stderr);
        if hit {
            assert!(
                lines.lines().any(|line| line == "lsc build: check hit m"),
                "{cache}: m's kept check was not read after the root changed size: {lines}"
            );
        } else {
            assert!(
                lines.lines().any(|line| line == "lsc build: check miss m"),
                "{cache}: m's kept check was read under LSC_CHECK_PLACE_TYPES=off: {lines}"
            );
            // `verify` names itself as the reason, ahead of the kill switch.
            let skipped = if second_env.contains(&verify) {
                "lsc build: executables not used: LSC_CHECK_CACHE=verify"
            } else {
                "lsc build: executables not used: LSC_CHECK_PLACE_TYPES=off"
            };
            assert!(said(&after, skipped), "{cache}: an off build looked kept executables up: {lines}");
            assert!(
                !said(&after, "lsc build: cache hit"),
                "{cache}: an off build took a kept executable: {lines}"
            );
        }
        let fresh = store_build_of(&directory, "main.lsc", &format!("{cache}-fresh"), None, &[]);
        assert!(fresh.status.success(), "{cache}: {}", text(&fresh.stderr));
        assert!(
            std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap()
                == std::fs::read(directory.join(format!("out-{cache}-fresh/out"))).unwrap(),
            "{cache}: the kept check gave other bytes than a fresh build: {lines}"
        );
    }
}

/// A generic library function that changes a field in place, called with a
/// type of the first root's (`Thing`): whatever of that call a kept job of
/// the library holds, its types are moved as types, by each start type's
/// kind, name and canonical form (`checkClosureStartMap`), never as nodes.
/// So a second root that declares another `Thing`, or none, either merges
/// the job to what checking it gives, or does not read it: each builds the
/// bytes a build without the store gives, and under `verify` no hit
/// differs. It asserts those bytes and `verify`, not which job holds a
/// root's type.
#[cfg(target_os = "linux")]
#[test]
fn a_library_job_called_with_a_roots_type_in_place_builds_plain_bytes_under_other_roots() {
    let directory = scratch("closure-place-receiver-root-type");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("g")).unwrap();
    // `one` comes after `grow`, so that `grow` is in g's job (the last
    // function is checked on its own).
    std::fs::write(
        directory.join("g/g.lsc"),
        "struct Bag<T>:\n  items: List<T>\n\npub fn grow<T>(x: T) -> int:\n  mut b = Bag(items: [x])\n  \
         now b.items.push(x)\n  b.items.length()\n\npub fn one() -> int:\n  1\n",
    )
    .unwrap();
    let numbers: Vec<String> = (0..4000).map(|i| i.to_string()).collect();
    std::fs::write(
        directory.join("main.lsc"),
        format!(
            "import g\n\nstruct Thing:\n  a: int\n\nfn many() -> List<int>:\n  [{}]\n\nfn main[log]():\n  \
             log(g.grow(Thing(a: 1)))\n  log(g.grow(many().length()))\n",
            numbers.join(", ")
        ),
    )
    .unwrap();
    std::fs::write(
        directory.join("same.lsc"),
        "import g\n\nstruct Thing:\n  b: str\n  c: int\n\nfn main[log]():\n  log(g.grow(Thing(b: \"x\", c: 2)))\n",
    )
    .unwrap();
    std::fs::write(directory.join("none.lsc"), "import g\n\nfn main[log]():\n  log(g.grow(5))\n").unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(closure_refusals(&first).is_empty(), "{}", text(&first.stderr));
    for root in ["same", "none"] {
        let source = format!("{root}.lsc");
        let plain = store_build_of(&directory, &source, &format!("plain-{root}"), None, &[]);
        assert!(plain.status.success(), "{root}: {}", text(&plain.stderr));
        let want = std::fs::read(directory.join(format!("out-plain-{root}/out"))).unwrap();
        let shared = store_build_of(&directory, &source, &format!("shared-{root}"), Some(&store), &[]);
        assert!(shared.status.success(), "{root}: {}", text(&shared.stderr));
        eprintln!("{root}: {}", closure_counts(&shared));
        assert!(
            std::fs::read(directory.join(format!("out-shared-{root}/out"))).unwrap() == want,
            "{root}: the store gave other bytes: {}",
            text(&shared.stderr)
        );
        let verified = store_build_of(
            &directory,
            &source,
            &format!("verify-{root}"),
            Some(&store),
            &[("LSC_CHECK_CACHE", "verify")],
        );
        assert!(verified.status.success(), "{root} under verify: {}", text(&verified.stderr));
        assert!(
            !text(&verified.stderr).contains("LSC_CLOSURE_MISMATCH"),
            "{root}: {}",
            text(&verified.stderr)
        );
    }
}

/// The root's own runs still key on its test file: a prod build lists
/// test_main.lsc among its prod test files and a `--dev` build among those
/// whose sums trap, so the two never share the root's closure job, while a
/// second prod build of the run does.
#[cfg(target_os = "linux")]
#[test]
fn a_prod_and_a_dev_build_of_one_test_root_do_not_share_its_closure_job() {
    let directory = scratch("closure-test-root-kinds");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    std::fs::rename(directory.join("main.lsc"), directory.join("test_main.lsc")).unwrap();
    let root_hit = "lsc build: check hit test_main.lsc: its closure job merged";
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "test_main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    // The store's executable entry would serve the same build whole, so it
    // goes: the second build checks, and its root's job comes from the
    // store's check entries.
    std::fs::remove_dir_all(store.join("build")).unwrap();
    let again = store_build_of(&directory, "test_main.lsc", "two", Some(&store), &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(
        said(&again, root_hit),
        "a second prod build did not share the root's job: {}",
        text(&again.stderr)
    );
    let plain = store_build_args(&directory, "test_main.lsc", "plain", None, &[], &["--dev"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let dev = store_build_args(&directory, "test_main.lsc", "dev", Some(&store), &[], &["--dev"]);
    assert!(dev.status.success(), "{}", text(&dev.stderr));
    assert!(!said(&dev, root_hit), "a --dev build merged the prod build's root job: {}", text(&dev.stderr));
    assert!(
        std::fs::read(directory.join("out-dev/out")).unwrap()
            == std::fs::read(directory.join("out-plain/out")).unwrap(),
        "the --dev build with the store gave other bytes: {}",
        text(&dev.stderr)
    );
}

/// A closure hit that differs from checking it again (forced here by
/// `LSC_TEST_CHECK_VERIFY=closure-differ:m`) fails the build with lsc's own
/// error, one `LSC_CLOSURE_MISMATCH` line and exit status 6, apart from a
/// program's errors, and writes the store's trip file, so every later build
/// of the run takes no closure hit and says why.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_hit_that_differs_from_checking_it_again_exits_6_and_trips_the_store() {
    let directory = scratch("closure-mismatch");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    // Its home and state in the test's folder, where its forced mismatch
    // must log no timings record (`lsc_command`; alert 3a0404ff).
    let home = directory.join("home");
    let state = directory.join("state");
    let differs = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[
            ("LSC_TEST_CHECK_VERIFY", "closure-differ:m"),
            ("HOME", home.to_str().unwrap()),
            ("XDG_STATE_HOME", state.to_str().unwrap()),
        ],
    );
    let err = text(&differs.stderr);
    assert_eq!(differs.status.code(), Some(6), "{err}");
    let logged = timings_logs_under(&[&home, &state]);
    assert!(logged.is_empty(), "the forced closure mismatch logged timings: {logged:?}");
    assert_eq!(
        err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=m run=")).count(),
        1,
        "{err}"
    );
    assert!(err.contains("error: lsc's closure store: the closure job of m differs"), "{err}");
    assert!(store.join("closure-off").exists(), "no trip file: {err}");
    let after = store_build_of(&directory, "other.lsc", "three", Some(&store), &[]);
    assert!(after.status.success(), "{}", text(&after.stderr));
    let refusals = closure_refusals(&after);
    assert_eq!(refusals.len(), 1, "{}", text(&after.stderr));
    assert!(refusals[0].contains("closure-off is there"), "{refusals:?}");
    assert!(!text(&after.stderr).contains("its closure job merged"), "{}", text(&after.stderr));
}

/// The kill switches: the host's kill file (`/etc/lsc/closure-store.off`,
/// taken here through `LSC_TEST_CLOSURE_HOST_OFF`, which adds a path
/// beside it), one lsc cannot look at (in a folder it may not search),
/// `LSC_CHECK_ACROSS=off`, `on` and `count`, and `LSC_CHECK_RELOCATE=off`.
/// Each turns closure reuse off with one line, and the build takes no
/// closure hit and builds the same bytes. A kill file that is not there
/// turns nothing off: that build merges m's closure job.
#[cfg(target_os = "linux")]
#[test]
fn the_kill_switches_turn_the_closure_store_off() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("closure-kill");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let off_file = directory.join("host.off");
    std::fs::write(&off_file, "").unwrap();
    let off_path = off_file.to_str().unwrap().to_string();
    // A kill file in a folder lsc may not search: looking at it fails
    // with "permission denied", not "not found". As root, which searches
    // any folder, the case is left out.
    let locked = directory.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    let locked_off = locked.join("host.off");
    std::fs::write(&locked_off, "").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let locked_path = locked_off.to_str().unwrap().to_string();
    let unsearchable = matches!(
        std::fs::metadata(&locked_off),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied
    );
    let mut cases: Vec<(&str, (&str, &str), String)> = vec![
        ("the kill file", ("LSC_TEST_CLOSURE_HOST_OFF", &off_path), format!("kill file {off_path} is there")),
        (
            "LSC_CHECK_ACROSS=off",
            ("LSC_CHECK_ACROSS", "off"),
            "LSC_CHECK_ACROSS=off takes no closure reuse".to_string(),
        ),
        (
            "LSC_CHECK_ACROSS=on",
            ("LSC_CHECK_ACROSS", "on"),
            "LSC_CHECK_ACROSS=on takes no closure reuse".to_string(),
        ),
        (
            "LSC_CHECK_ACROSS=count",
            ("LSC_CHECK_ACROSS", "count"),
            "LSC_CHECK_ACROSS=count takes no closure reuse".to_string(),
        ),
        (
            "LSC_CHECK_RELOCATE=off",
            ("LSC_CHECK_RELOCATE", "off"),
            "LSC_CHECK_RELOCATE=off (closure keys need it on)".to_string(),
        ),
    ];
    if unsearchable {
        cases.push((
            "a kill file lsc cannot look at",
            ("LSC_TEST_CLOSURE_HOST_OFF", &locked_path),
            format!("kill file {locked_path} cannot be read: "),
        ));
    }
    let mut failed: Vec<String> = Vec::new();
    for (i, (what, setting, why)) in cases.iter().enumerate() {
        let cache = format!("killed-{i}");
        let built = store_build_of(&directory, "other.lsc", &cache, Some(&store), &[*setting]);
        let refusals = closure_refusals(&built);
        if !built.status.success() {
            failed.push(format!("{what}: failed: {}", text(&built.stderr)));
        } else if refusals.len() != 1 || !refusals[0].contains(why.as_str()) {
            failed.push(format!("{what}: not one line with {why:?}: {refusals:?}"));
        } else if text(&built.stderr).contains("its closure job merged") {
            failed.push(format!("{what}: a closure hit: {}", text(&built.stderr)));
        } else if std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() != want {
            failed.push(format!("{what}: other bytes"));
        }
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(failed.is_empty(), "{failed:#?}");
    let missing = directory.join("no-such.off");
    let on = store_build_of(
        &directory,
        "other.lsc",
        "missing",
        Some(&store),
        &[("LSC_TEST_CLOSURE_HOST_OFF", missing.to_str().unwrap())],
    );
    assert!(on.status.success(), "{}", text(&on.stderr));
    assert!(closure_refusals(&on).is_empty(), "a missing kill file: {}", text(&on.stderr));
    assert!(
        said(&on, "lsc build: check hit m: its closure job merged"),
        "a missing kill file turned the store off: {}",
        text(&on.stderr)
    );
    assert!(
        std::fs::read(directory.join("out-missing/out")).unwrap() == want,
        "a missing kill file: other bytes"
    );
}

/// The closure counts line a build printed (`check closure: ...`).
#[cfg(target_os = "linux")]
fn closure_counts(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .find(|line| line.starts_with("lsc build: check closure: "))
        .unwrap_or("")
        .to_string()
}

/// A closure job refused before its merge (forced here by
/// `LSC_TEST_CHECK_VERIFY=refuse:m`, as a recorded read that differs
/// refuses one) is counted and said, m is checked again, and the build
/// gives the bytes a build without the store gives.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_closure_job_is_checked_again_and_builds_the_same_bytes() {
    let directory = scratch("closure-refused");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let refused = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[("LSC_TEST_CHECK_VERIFY", "refuse:m")],
    );
    let err = text(&refused.stderr);
    assert!(refused.status.success(), "{err}");
    assert!(
        said(
            &refused,
            "lsc build: check closure job of m refused: a refusal for the test (LSC_TEST_CHECK_VERIFY)"
        ),
        "{err}"
    );
    assert!(!err.contains("its closure job merged"), "{err}");
    assert!(closure_counts(&refused).contains(" 1 refused,"), "{err}");
    // The root's miss (run 0) starts the job workers, so m's entry is read
    // ahead for them, and m's turn takes it: the refusal is of the entry
    // read then.
    let [entries, taken, dropped] = read_ahead_counts(read_ahead_line(&err));
    assert_eq!([entries, taken, dropped], [1, 1, 0], "{err}");
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the refused build gave other bytes: {err}"
    );
}

/// A closure job refused at the run whose miss starts the job workers (m:
/// the root misses first, without starting them, as D(first) has a mark in
/// the cache home) is not read ahead again for them: that run is past its
/// own closure lookup, so an entry kept for it would be neither taken nor
/// dropped. The build gives the bytes a build without the store gives.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_job_refused_where_the_workers_start_is_not_read_ahead_again() {
    let directory = scratch("closure-refused-start");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    // D(first)'s mark and other.lsc's kept jobs, in cache home two.
    let marked = store_build_of(&directory, "other.lsc", "two", None, &[]);
    assert!(marked.status.success(), "{}", text(&marked.stderr));
    // A root body that interns types of its own: the root misses, and so
    // does m, whose kept job in cache home two was keyed after the old
    // root's delta.
    std::fs::write(
        directory.join("other.lsc"),
        "import m\n\nfn theirs() -> str:\n  \"other\"\n\nfn main[log]():\n  log(theirs())\n  log([\"a\"].map(x => x.length()).length())\n  log(m.s().add(m.f(), saturate))\n",
    )
    .unwrap();
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let refused = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[("LSC_TEST_CHECK_VERIFY", "refuse:m")],
    );
    let err = text(&refused.stderr);
    assert!(refused.status.success(), "{err}");
    assert!(
        said(
            &refused,
            "lsc build: check closure job of m refused: a refusal for the test (LSC_TEST_CHECK_VERIFY)"
        ),
        "{err}"
    );
    assert!(said(&refused, "lsc build: check miss other.lsc"), "{err}");
    assert!(
        err.lines().any(|line| line.starts_with("lsc build: check jobs: ") && line.contains(" from run 1 ")),
        "the workers did not start at m: {err}"
    );
    let [entries, taken, dropped] = read_ahead_counts(read_ahead_line(&err));
    assert_eq!(entries, taken + dropped, "an entry read ahead was neither taken nor dropped: {err}");
    assert_eq!(entries, 0, "m's own entry was read ahead again: {err}");
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the refused build gave other bytes: {err}"
    );
}

/// A closure hit the production sample draws (forced here by
/// `LSC_TEST_CHECK_VERIFY=closure:m`, as one key in 50 is drawn) is
/// checked again and compared; where the two are the same the build goes
/// on, with the hit merged, and gives the bytes a build without the store
/// gives.
#[cfg(target_os = "linux")]
#[test]
fn a_sampled_closure_hit_that_compares_equal_is_merged() {
    let directory = scratch("closure-sampled");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let sampled = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[("LSC_TEST_CHECK_VERIFY", "closure:m")],
    );
    let err = text(&sampled.stderr);
    assert!(sampled.status.success(), "{err}");
    assert!(said(&sampled, "lsc build: check hit m: its closure job merged"), "{err}");
    assert!(closure_counts(&sampled).contains(" 1 compared, 0 differed;"), "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(!store.join("closure-off").exists(), "a trip file: {err}");
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the sampled build gave other bytes: {err}"
    );
}

/// Two programs of one run that share modules m and n, for the closure
/// sample's budget and cap: `closure_programs` with n beside m.
#[cfg(target_os = "linux")]
fn closure_programs_two(directory: &Path) {
    closure_programs(directory);
    std::fs::create_dir_all(directory.join("n")).unwrap();
    std::fs::write(
        directory.join("n/n.lsc"),
        "pub fn g() -> int:\n  2\n\npub fn t() -> int:\n  [3].map(x => x.add(2, saturate)).length()\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\nimport n\n\nfn mine() -> int:\n  5\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(mine(), saturate))\n  log(n.g().add(n.t(), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import m\nimport n\n\nfn theirs() -> str:\n  \"other\"\n\nfn main[log]():\n  log(theirs())\n  log(m.s().add(m.f(), saturate))\n  log(n.t().add(n.g(), saturate))\n",
    )
    .unwrap();
}

/// The lines a build said that start with `prefix`.
#[cfg(target_os = "linux")]
fn said_starting(output: &Output, prefix: &str) -> Vec<String> {
    text(&output.stderr).lines().filter(|l| l.starts_with(prefix)).map(str::to_string).collect()
}

/// The closure store's sample checks a drawn hit again only within its
/// budget and the cutoff's time cap: with m and n both drawn
/// (`LSC_TEST_CHECK_DRAW`) and each check again counted as 300 ms
/// (`LSC_TEST_CHECK_FRESH_MS`, past the 250 ms cap), the first is checked
/// again and compared and the second is not, counted as capped and said;
/// both merge, and the build gives the bytes a build without the store
/// gives. `LSC_CHECK_CLOSURE_SAMPLE=all`, the kill switch, checks both.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_sample_past_its_time_cap_checks_no_more_hits_and_counts_them() {
    let directory = scratch("closure-sample-cap");
    let _holder = ClosureHolder::of(&directory);
    closure_programs_two(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let drawn = [("LSC_TEST_CHECK_DRAW", "m|n"), ("LSC_TEST_CHECK_FRESH_MS", "300")];
    let capped = store_build_of(&directory, "other.lsc", "two", Some(&store), &drawn);
    let err = text(&capped.stderr);
    assert!(capped.status.success(), "{err}");
    assert!(said(&capped, "lsc build: check hit m: its closure job merged"), "{err}");
    assert!(said(&capped, "lsc build: check hit n: its closure job merged"), "{err}");
    let skipped = said_starting(&capped, "lsc build: check closure sample skipped ");
    assert_eq!(skipped.len(), 1, "{err}");
    assert!(skipped[0].ends_with(": past its cap of 250 ms"), "{err}");
    assert!(
        closure_counts(&capped).contains(" 0 sample skipped, 1 sample capped, 1 compared, 0 differed;"),
        "{err}"
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the capped build gave other bytes: {err}"
    );
    let mut every = drawn.to_vec();
    every.push(("LSC_CHECK_CLOSURE_SAMPLE", "all"));
    let all = store_build_of(&directory, "other.lsc", "three", Some(&store), &every);
    let err = text(&all.stderr);
    assert!(all.status.success(), "{err}");
    assert!(said_starting(&all, "lsc build: check closure sample skipped ").is_empty(), "{err}");
    assert!(
        closure_counts(&all).contains(" 0 sample skipped, 0 sample capped, 2 compared, 0 differed;"),
        "{err}"
    );
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "all gave other bytes: {err}");
}

/// The closure store's entries the job workers' look ahead read
/// (`checkKeptAhead`) are merged at their runs' turns as read then, unless
/// `LSC_CHECK_CLOSURE_LEAN=off`: a program whose own module `aa` misses
/// before m starts the workers, m's entry is read ahead and taken at its
/// turn, the delta of module `zz`, checked after m's hit, is left out, and
/// the build gives the bytes the kill switch's build and a build without
/// the store give, with the same closure counts.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_entry_read_ahead_merges_at_its_turn_and_builds_the_same_bytes() {
    let directory = scratch("closure-read-ahead");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    std::fs::create_dir_all(directory.join("aa")).unwrap();
    std::fs::write(directory.join("aa/aa.lsc"), "pub fn g() -> int:\n  7\n").unwrap();
    closure_later_programs(&directory, "import aa\nimport m\nimport zz\n", "aa.g().add(");
    closure_later_module(&directory, 10);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let mut counts = Vec::new();
    for (switch, cache) in [("on", "on"), ("off", "off")] {
        let store = closure_store(&directory, &format!("store-{switch}"), Some(this_owner()));
        closure_later_module(&directory, 9);
        let first = store_build_of(&directory, "main.lsc", &format!("one-{cache}"), Some(&store), &[]);
        assert!(first.status.success(), "{}", text(&first.stderr));
        closure_later_module(&directory, 10);
        let env: Vec<(&str, &str)> = if switch == "off" {
            vec![("LSC_MODULE_KEYS", "on"), ("LSC_CHECK_CLOSURE_LEAN", "off")]
        } else {
            vec![("LSC_MODULE_KEYS", "on")]
        };
        let second = store_build_of(&directory, "other.lsc", cache, Some(&store), &env);
        let err = text(&second.stderr);
        assert!(second.status.success(), "LSC_CHECK_CLOSURE_LEAN={switch}: {err}");
        assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{switch}: {err}");
        assert!(missed_after_hit(&err, "m", "zz"), "{switch}: zz was not checked after m's hit: {err}");
        let ahead = err.lines().find(|line| line.starts_with("lsc build: check closure read ahead: "));
        if switch == "off" {
            assert!(ahead.is_none(), "the kill switch read ahead: {err}");
        } else {
            let ahead = ahead.unwrap_or_else(|| panic!("no read-ahead line: {err}"));
            let [entries, taken, dropped] = read_ahead_counts(ahead);
            assert!(taken >= 1, "no entry read ahead was taken at its turn: {err}");
            assert_eq!(entries, taken, "an entry read ahead was not taken at its turn: {err}");
            assert_eq!(dropped, 0, "an entry read ahead was dropped: {err}");
            assert!(read_ahead_left_out(ahead) >= 1, "no checked run's delta was left out: {err}");
        }
        assert!(
            std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() == want,
            "LSC_CHECK_CLOSURE_LEAN={switch} gave other bytes: {err}"
        );
        let line = closure_counts(&second);
        counts.push(line.split(';').next().unwrap_or("").to_string());
    }
    assert_eq!(counts[0], counts[1], "the closure counts differ between on and off");
}

/// The `check merge decode: N merges, M merges decoded twice` line's two
/// counts, or None where the log has no such line.
#[cfg(target_os = "linux")]
fn merge_decode_counts(err: &str) -> Option<(usize, usize)> {
    let line = err.lines().find_map(|line| line.strip_prefix("lsc build: check merge decode: "))?;
    let (merges, rest) = line.split_once(" merges, ")?;
    let (twice, _) = rest.split_once(" merges decoded twice")?;
    Some((merges.parse().ok()?, twice.parse().ok()?))
}

/// A build whose check merges kept jobs (a closure-store hit read ahead
/// and taken at its turn, and the job workers' runs) says how many merges
/// it made and how many of them decoded the delta's largest tables twice:
/// none by default, every one under the kill switch
/// `LSC_CHECK_MERGE_DECODE=twice` and under the test hook that makes each
/// merge's second read find another type map
/// (`LSC_TEST_CHECK_VERIFY=merge-twice`). All three give the bytes a build
/// without the store gives.
#[cfg(target_os = "linux")]
#[test]
fn a_build_counts_its_merges_decoded_twice_none_by_default_and_every_one_under_twice_or_the_hook() {
    let directory = scratch("merge-decode-counts");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    std::fs::create_dir_all(directory.join("aa")).unwrap();
    std::fs::write(directory.join("aa/aa.lsc"), "pub fn g() -> int:\n  7\n").unwrap();
    closure_later_programs(&directory, "import aa\nimport m\nimport zz\n", "aa.g().add(");
    closure_later_module(&directory, 10);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let ways: [(&str, &[(&str, &str)]); 3] = [
        ("once", &[]),
        ("twice", &[("LSC_CHECK_MERGE_DECODE", "twice")]),
        ("hook", &[("LSC_TEST_CHECK_VERIFY", "merge-twice")]),
    ];
    for (way, env) in ways {
        let store = closure_store(&directory, &format!("store-{way}"), Some(this_owner()));
        closure_later_module(&directory, 9);
        let first = store_build_of(&directory, "main.lsc", &format!("one-{way}"), Some(&store), &[]);
        assert!(first.status.success(), "{}", text(&first.stderr));
        closure_later_module(&directory, 10);
        let second = store_build_of(&directory, "other.lsc", way, Some(&store), env);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{way}: {err}");
        assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{way}: {err}");
        let (merges, twice) =
            merge_decode_counts(&err).unwrap_or_else(|| panic!("{way}: no merge decode line: {err}"));
        assert!(merges >= 1, "{way}: no merges: {err}");
        let want_twice = if way == "once" { 0 } else { merges };
        assert_eq!(twice, want_twice, "{way}: merges decoded twice: {err}");
        assert_eq!(
            err.contains(" merges decoded twice (LSC_CHECK_MERGE_DECODE=twice)"),
            way == "twice",
            "{way}: the kill switch's mark: {err}"
        );
        assert!(
            std::fs::read(directory.join(format!("out-{way}/out"))).unwrap() == want,
            "{way} gave other bytes: {err}"
        );
    }
}

/// `closure_programs`, with module `zz` imported last by both programs,
/// `other.lsc` importing `imports` and logging `before` ahead of m's sum:
/// with `zz` changed between the two builds (`closure_later_module`), m's
/// closure job hits and `zz` is checked after it.
#[cfg(target_os = "linux")]
fn closure_later_programs(directory: &Path, imports: &str, before: &str) {
    std::fs::write(
        directory.join("main.lsc"),
        "import m\nimport zz\n\nfn mine() -> int:\n  5\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(mine(), saturate))\n  log(zz.h())\n  log(zz.end())\n",
    )
    .unwrap();
    let close = if before.is_empty() { "" } else { ", saturate)" };
    std::fs::write(
        directory.join("other.lsc"),
        format!(
            "{imports}\nfn theirs() -> str:\n  \"other\"\n\nfn main[log]():\n  log(theirs())\n  log({before}m.s().add(m.f(), saturate){close})\n  log(zz.h())\n  log(zz.end())\n"
        ),
    )
    .unwrap();
}

/// Module `zz` of `closure_later_programs`: `h`, which calls m's `f` and
/// holds `value`, and `end`, so that `h` is not the program's last function,
/// which the check loop leaves to its end.
#[cfg(target_os = "linux")]
fn closure_later_module(directory: &Path, value: u32) {
    std::fs::create_dir_all(directory.join("zz")).unwrap();
    std::fs::write(
        directory.join("zz/zz.lsc"),
        format!(
            "import m\n\npub fn h() -> int:\n  [{value}].map(x => x.add(m.f(), saturate)).length()\n\npub fn end() -> int:\n  3\n"
        ),
    )
    .unwrap();
}

/// Whether build log `err` says module `later` missed after module `hit`'s
/// closure job merged.
#[cfg(target_os = "linux")]
fn missed_after_hit(err: &str, hit: &str, later: &str) -> bool {
    let lines: Vec<&str> = err.lines().collect();
    let merged = format!("lsc build: check hit {hit}: its closure job merged");
    let missed = format!("lsc build: check miss {later}");
    match (lines.iter().position(|l| *l == merged), lines.iter().position(|l| *l == missed)) {
        (Some(h), Some(m)) => m > h,
        _ => false,
    }
}

/// The entries a `check closure read ahead:` line says were read ahead,
/// taken at their runs' turns and dropped at turns that ended earlier.
#[cfg(target_os = "linux")]
fn read_ahead_line(err: &str) -> &str {
    err.lines()
        .find(|line| line.starts_with("lsc build: check closure read ahead: "))
        .unwrap_or_else(|| panic!("no read-ahead line: {err}"))
}

/// The entries, taken and dropped counts of a read-ahead line.
#[cfg(target_os = "linux")]
fn read_ahead_counts(line: &str) -> [usize; 3] {
    let counts = line.split("; ").next().unwrap_or("");
    let mut out = [0; 3];
    for (at, part) in counts.split(", ").enumerate().take(3) {
        out[at] = part
            .rsplit(": ")
            .next()
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("an unread read-ahead line: {line}"));
    }
    out
}

/// The checked runs' deltas a `check closure read ahead:` line says were
/// left out (`LSC_CHECK_CLOSURE_LEAN`).
#[cfg(target_os = "linux")]
fn read_ahead_left_out(line: &str) -> usize {
    line.split("; ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("an unread read-ahead line: {line}"))
}

/// Under `LSC_MODULE_KEYS=verify`, a run checked after a closure hit (module
/// `zz`, after m's) keeps its delta, which the module keys' compare reads,
/// so the read-ahead line says none was left out; the build passes, alone and with
/// `LSC_CHECK_CACHE=verify` too, and gives the bytes a build without the
/// store gives.
#[cfg(target_os = "linux")]
#[test]
fn a_run_checked_after_a_closure_hit_under_the_module_keys_verify_keeps_its_delta() {
    let directory = scratch("closure-lean-module-keys");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    closure_later_programs(&directory, "import m\nimport zz\n", "");
    closure_later_module(&directory, 10);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    for (name, env) in [
        ("keys", vec![("LSC_MODULE_KEYS", "verify")]),
        ("both", vec![("LSC_MODULE_KEYS", "verify"), ("LSC_CHECK_CACHE", "verify")]),
    ] {
        let store = closure_store(&directory, &format!("store-{name}"), Some(this_owner()));
        closure_later_module(&directory, 9);
        let first = store_build_of(&directory, "main.lsc", &format!("one-{name}"), Some(&store), &[]);
        assert!(first.status.success(), "{}", text(&first.stderr));
        closure_later_module(&directory, 10);
        let second = store_build_of(&directory, "other.lsc", name, Some(&store), &env);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{name}: {err}");
        assert!(closure_counts(&second).contains(" 0 differed"), "{name}: {err}");
        assert!(missed_after_hit(&err, "m", "zz"), "{name}: zz was not checked after m's hit: {err}");
        if name == "keys" {
            let ahead = err
                .lines()
                .find(|line| line.starts_with("lsc build: check closure read ahead: "))
                .unwrap_or_else(|| panic!("no read-ahead line: {err}"));
            assert_eq!(read_ahead_left_out(ahead), 0, "a delta the module keys compare was left out: {err}");
            assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{err}");
        }
        assert!(
            std::fs::read(directory.join(format!("out-{name}/out"))).unwrap() == want,
            "{name} gave other bytes: {err}"
        );
    }
}

/// A closure job whose merge stops part way (forced here by
/// `LSC_TEST_CHECK_VERIFY=closure-broken:m`) is removed from the store, as
/// a private kept job is, and every run is checked again; the build gives
/// the bytes a build without the store gives, and so does the next build
/// of the run.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_job_whose_merge_stops_part_way_is_removed_from_the_store() {
    let directory = scratch("closure-broken");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let broken = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[("LSC_TEST_CHECK_VERIFY", "closure-broken:m")],
    );
    let err = text(&broken.stderr);
    assert!(broken.status.success(), "{err}");
    assert!(
        said(
            &broken,
            "lsc build: check closure job of m stopped part way: it is removed, and every run is checked again, without jobs"
        ),
        "{err}"
    );
    assert!(
        std::fs::read(directory.join("out-two/out")).unwrap() == want,
        "the broken build gave other bytes: {err}"
    );
    let next = store_build_of(&directory, "other.lsc", "three", Some(&store), &[]);
    assert!(next.status.success(), "{}", text(&next.stderr));
    assert!(!text(&next.stderr).contains("stopped part way"), "{}", text(&next.stderr));
    assert!(
        std::fs::read(directory.join("out-three/out")).unwrap() == want,
        "the next build gave other bytes"
    );
}

/// `lsc check` takes a closure hit from the store as `lsc build` does,
/// and says so with its own prefix; `lsc run` and `lsc test`, which take
/// no closure store, each say so in one line and run, and none of their
/// build or check children writes to the store each was given.
#[cfg(target_os = "linux")]
#[test]
fn lsc_check_takes_a_closure_hit_and_lsc_run_says_it_takes_no_store() {
    let directory = scratch("closure-check-run");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let checked = store_lsc(&directory, &["check", "other.lsc"], "check", Some(&store), &[]);
    let err = text(&checked.stderr);
    assert!(checked.status.success(), "{err}");
    assert!(!err.contains("closure store not used"), "{err}");
    assert!(said(&checked, "lsc check: check hit m: its closure job merged"), "{err}");
    // The run and the test below each get a store of their own and a cache
    // home of their own. The run's store holds m's job, kept by a build of
    // main.lsc, and the run asks for m's merge to stop part way
    // (`LSC_TEST_CHECK_VERIFY=closure-broken:m`), so a build child that
    // took a hit there would remove it; the test's is empty but for its
    // owner record, so a build child that took it would keep its check
    // jobs there. Neither the run's nor the test's own children (their
    // builds and checks, started in lsc's raw form with the parent's
    // environment) take it: each store holds the same files after as
    // before.
    let run_store = closure_store(&directory, "store-run", Some(this_owner()));
    let filled = store_build_of(&directory, "main.lsc", "fill", Some(&run_store), &[]);
    assert!(filled.status.success(), "{}", text(&filled.stderr));
    let before = files_under(&run_store);
    let ran = store_lsc(
        &directory,
        &["run", "other.lsc"],
        "run",
        Some(&run_store),
        &[("LSC_TEST_CHECK_VERIFY", "closure-broken:m")],
    );
    let err = text(&ran.stderr);
    assert!(ran.status.success(), "{err}");
    let after = files_under(&run_store);
    assert!(before == after, "lsc run's children used the store: {before:?} then {after:?}");
    assert_eq!(
        err.lines()
            .filter(|line| *line
                == "lsc run: closure store not used: lsc run takes no closure store (only lsc build and lsc check do)")
            .count(),
        1,
        "{err}"
    );
    // The probe works: `lsc build` of the same program with the same store
    // and switch takes the hit, stops part way and removes m's job.
    let built = store_build_of(
        &directory,
        "other.lsc",
        "probe",
        Some(&run_store),
        &[("LSC_TEST_CHECK_VERIFY", "closure-broken:m")],
    );
    let err = text(&built.stderr);
    assert!(built.status.success(), "{err}");
    assert!(
        said(
            &built,
            "lsc build: check closure job of m stopped part way: it is removed, and every run is checked again, without jobs"
        ),
        "{err}"
    );
    std::fs::write(
        directory.join("m/m.test.lsc"),
        "import lsc/testing\n\ndescribe \"f\":\n  it \"is one\":\n    testing.expectEqual(f(), 1)!\n",
    )
    .unwrap();
    let test_store = closure_store(&directory, "store-test", Some(this_owner()));
    let before = files_under(&test_store);
    let tested = store_lsc(&directory, &["test", "m/m.test.lsc"], "test", Some(&test_store), &[]);
    let err = text(&tested.stderr);
    assert!(tested.status.success(), "{err}\n{}", text(&tested.stdout));
    let after = files_under(&test_store);
    assert!(before == after, "lsc test's children used the store: {before:?} then {after:?}");
    assert_eq!(
        err.lines()
            .filter(|line| *line
                == "lsc test: closure store not used: lsc test takes no closure store (only lsc build and lsc check do)")
            .count(),
        1,
        "{err}"
    );
    let unset = store_lsc(&directory, &["run", "other.lsc"], "run", None, &[]);
    assert!(unset.status.success(), "{}", text(&unset.stderr));
    assert!(!text(&unset.stderr).contains("closure store"), "{}", text(&unset.stderr));
}

/// The folders around a store and its owner, checked before it is used,
/// and a trip file lsc may not read: a store whose `build` folder is a
/// symlink, one whose `check` folder is open to
/// its group, one in a folder that anyone may write to (0777, not
/// sticky), one named by a path through a symlink, one whose owner record
/// names another account's live process (pid 1, where this test can see
/// it and does not run as its owner) or one hidden from this account (pid
/// 1 under `hidepid`), one whose trip file is mode 000, and one of mode
/// 000, where lsc cannot look for its trip file, are each refused with
/// one line, and the build is byte for byte a build without the variable.
/// (A folder above the store owned by another account, which a test can't
/// make, is check_closure.test.lsc's.)
#[cfg(target_os = "linux")]
#[test]
fn a_store_whose_folders_or_owner_another_account_may_change_is_refused() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let directory = scratch("closure-around");
    let _holder = ClosureHolder::of(&directory);
    program(&directory);
    let plain = store_build(&directory, "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let me = this_owner();
    let linked = closure_store(&directory, "store-linked-build", Some(me));
    std::fs::create_dir_all(directory.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(directory.join("elsewhere"), linked.join("build")).unwrap();
    let open_check = closure_store(&directory, "store-open-check", Some(me));
    std::fs::create_dir(open_check.join("check")).unwrap();
    std::fs::set_permissions(open_check.join("check"), std::fs::Permissions::from_mode(0o770)).unwrap();
    let wide = closure_store(&directory, "wide/store", Some(me));
    std::fs::set_permissions(wide.parent().unwrap(), std::fs::Permissions::from_mode(0o777)).unwrap();
    let good = closure_store(&directory, "store-good", Some(me));
    let holder = closure_holder(&directory);
    std::os::unix::fs::symlink(&holder, directory.join("holder-link")).unwrap();
    let through_link = directory.join("holder-link").join("store-good");
    let tripped = closure_store(&directory, "store-tripped", Some(me));
    std::fs::write(tripped.join("closure-off"), "").unwrap();
    std::fs::set_permissions(tripped.join("closure-off"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut cases: Vec<(&str, PathBuf, String)> = vec![
        ("a symlinked build folder", linked.clone(), format!("{}/build is a symlink", linked.display())),
        ("an open check folder", open_check.clone(), "/check is not private (mode 0770".to_string()),
        (
            "a folder above anyone may write to",
            wide.clone(),
            format!(
                "{}, above the store, gives write to its group or others (mode 0777) and is not sticky",
                wide.parent().unwrap().display()
            ),
        ),
        ("a path through a symlink", through_link, "is not its real path".to_string()),
        ("a trip file of mode 000", tripped, "closure-off is there".to_string()),
    ];
    let my_uid = std::fs::metadata("/proc/self").unwrap().uid();
    // A store of mode 000: still private and this account's, but lsc may
    // not search it, so it cannot look for its trip file, which refuses
    // the store as a trip file that is there does (root searches any
    // folder, so the case needs another account).
    if my_uid != 0 {
        let unsearchable = closure_store(&directory, "store-unsearchable", Some(me));
        std::fs::set_permissions(&unsearchable, std::fs::Permissions::from_mode(0o000)).unwrap();
        cases.push((
            "a store lsc may not search for its trip file",
            unsearchable.clone(),
            format!("{}/closure-off cannot be read: ", unsearchable.display()),
        ));
    } else {
        eprintln!("the unsearchable store case is skipped: this test runs as root");
    }
    // Pid 1, where this test can read its stat and is not its owner: the
    // owner check refuses another account's process. Where /proc/1 is
    // hidden from this account (`hidepid`, as on the PR hosts), lsc can't
    // read its stat either, so an owner record naming it reads as ended.
    let init = std::fs::read_to_string("/proc/1/stat").ok().zip(std::fs::metadata("/proc/1").ok());
    match init {
        Some((_, meta)) if meta.uid() != my_uid => {
            let forged = closure_store(&directory, "store-forged", Some((1, start_time_of(1))));
            cases.push((
                "an owner record naming another account's process",
                forged,
                format!("its owner (pid 1) is another account's process (uid {})", meta.uid()),
            ));
        }
        Some(_) => {
            eprintln!("the forged owner case is skipped: /proc/1 is this account's");
        }
        None => {
            let forged = closure_store(&directory, "store-forged", Some((1, 0)));
            cases.push((
                "an owner record naming a process hidden from this account",
                forged,
                "the process that made it (pid 1, started at 0) has ended".to_string(),
            ));
        }
    }
    let mut failed: Vec<String> = Vec::new();
    for (i, (what, store, why)) in cases.iter().enumerate() {
        let cache = format!("refused-{i}");
        let built = store_build(&directory, &cache, Some(store), &[]);
        let err = text(&built.stderr);
        let said = closure_refusals(&built);
        if !built.status.success() {
            failed.push(format!("{what}: failed: {err}"));
        } else if said.len() != 1 || !said[0].contains(why.as_str()) {
            failed.push(format!("{what}: not one line with {why:?}: {said:?}"));
        } else if std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() != want {
            failed.push(format!("{what}: another binary than without the variable"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    let used = store_build(&directory, "used", Some(&good), &[]);
    assert!(used.status.success(), "{}", text(&used.stderr));
    assert!(closure_refusals(&used).is_empty(), "{}", text(&used.stderr));
}

/// Under `LSC_CHECK_CACHE=verify`, a closure hit that merges where
/// checking it again fails (forced here by `LSC_TEST_CHECK_VERIFY=fresh:m`)
/// is a closure mismatch, as one whose state differs is: one
/// `LSC_CLOSURE_MISMATCH` line, lsc's closure error, exit status 6 and the
/// store's trip file.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_hit_whose_check_again_fails_under_verify_exits_6_and_trips_the_store() {
    let directory = scratch("closure-verify-fresh");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    // Its home and state in the test's folder, where its forced mismatch
    // must log no timings record (`lsc_command`; alert 3a0404ff).
    let home = directory.join("home");
    let state = directory.join("state");
    let failed = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[
            ("LSC_CHECK_CACHE", "verify"),
            ("LSC_TEST_CHECK_VERIFY", "fresh:m"),
            ("HOME", home.to_str().unwrap()),
            ("XDG_STATE_HOME", state.to_str().unwrap()),
        ],
    );
    let err = text(&failed.stderr);
    assert_eq!(failed.status.code(), Some(6), "{err}");
    let logged = timings_logs_under(&[&home, &state]);
    assert!(logged.is_empty(), "the forced closure mismatch logged timings: {logged:?}");
    assert_eq!(
        err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=m run=")).count(),
        1,
        "{err}"
    );
    assert!(
        err.contains(
            "error: lsc's closure store: the closure job of m differs from checking it again (checking it again failed: LSC_TEST_CHECK_VERIFY: checking it again failed)"
        ),
        "{err}"
    );
    assert!(store.join("closure-off").exists(), "no trip file: {err}");
}

/// The cache entries under `dir`, at any depth, with their versions: each
/// file named by 64 hex digits and the first line of its meta file.
#[cfg(target_os = "linux")]
fn entries_under(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(listed) = std::fs::read_dir(&at) else { continue };
        for entry in listed {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap_or("");
            if name.len() != 64 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            if let Some(version) = text(&meta).lines().next() {
                out.push((path.clone(), version.to_string()));
            }
        }
    }
    out.sort();
    out
}

/// `entries_under`'s count of each version.
#[cfg(target_os = "linux")]
fn versions_under(dir: &Path) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for (_, version) in entries_under(dir) {
        *out.entry(version).or_insert(0) += 1;
    }
    out
}

/// A build that takes a closure hit keeps nothing made from it in its
/// cache home (144RTW R2 end to end): no lowered module, type memo, key
/// memo, encode pack, side or family, units entry or executable, where a
/// build without the store in a fresh cache home keeps lowered modules, a
/// type memo and an executable. What it keeps there is made apart from
/// the hit: the check jobs its workers checked from the loop's start
/// alone and its first part's entry (keyed by the start), module facts
/// put before the hit, and the tree entries, made from the sources alone.
/// R2: "after a build's first closure hit lsc keeps no lowered module, key
/// memo, encode pack, side or family, or link entry in the cache home:
/// those writes are skipped, not redirected". Its link takes the first
/// program's link entries from the store, and a link entry taken from the
/// store is a closure hit too, so it keeps no link entry there at all,
/// where a plain build keeps some. The closure hit's bytes are a plain
/// build's.
#[cfg(target_os = "linux")]
#[test]
fn a_build_that_takes_a_closure_hit_keeps_nothing_made_from_it_in_its_cache_home() {
    let directory = scratch("closure-home");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let made_after_the_check = [
        "lsc2-lower-cache 1",
        "lsc2-lower-g-marker 1",
        "lsc2-lower-key-memo 1",
        "lsc2-lower-module-key 1",
        "lsc2-encode-pack 2",
        "lsc2-encode-side 1",
        "lsc2-encode-family 2",
        "lsc2-units-cache 2",
        "lsc2-build-cache 1",
    ];
    let plain_versions = versions_under(&directory.join("cache-plain"));
    assert!(
        plain_versions.contains_key("lsc2-lower-cache 1")
            && plain_versions.contains_key("lsc2-lower-g-marker 1")
            && plain_versions.contains_key("lsc2-build-cache 1"),
        "a build without the store keeps no lowered module, G marker or executable: {plain_versions:?}"
    );
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(said(&second, "lsc build: check hit m: its closure job merged"), "{err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    let home = versions_under(&directory.join("cache-two"));
    let kept: Vec<&&str> = made_after_the_check.iter().filter(|v| home.contains_key(**v)).collect();
    assert!(kept.is_empty(), "the cache home keeps {kept:?} after a closure hit: {home:?}");
    // The lowering's type memo, named `type-names-<16 hex>` (so
    // `entries_under` does not see it), is written after the check too:
    // a plain build keeps one, the closure hit's build none.
    let plain_memos = type_memos_under(&directory.join("cache-plain"));
    assert!(!plain_memos.is_empty(), "a build without the store keeps no type memo");
    let memos = type_memos_under(&directory.join("cache-two"));
    assert!(memos.is_empty(), "the cache home keeps a type memo after a closure hit: {memos:?}");
    // The link took closure entries before the check: from the first,
    // the cache home keeps no link entry, where a plain build keeps some.
    assert!(!link_closure_hits(&second).is_empty(), "the link took no closure entry: {err}");
    let links = |cache: &str| -> Vec<PathBuf> {
        entries_under(&directory.join(cache))
            .into_iter()
            .filter(|(_, version)| version == "lsc2-link-cache 1")
            .map(|(path, _)| path)
            .collect()
    };
    assert!(!links("cache-plain").is_empty(), "a build without the store keeps no link entry");
    let hit_links = links("cache-two");
    assert!(hit_links.is_empty(), "the closure hit's build keeps link entries: {hit_links:?}");
}

/// Every file under `dir`, at any depth, by its path.
#[cfg(target_os = "linux")]
fn files_under(dir: &Path) -> std::collections::BTreeSet<PathBuf> {
    let mut out = std::collections::BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(listed) = std::fs::read_dir(&at) else { continue };
        for entry in listed {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path);
            }
        }
    }
    out
}

/// The lowering's type memos under `dir`, at any depth: each file named
/// `type-names-` and 16 hex digits (lower_types_key.lsc, `typeMemoKey`).
#[cfg(target_os = "linux")]
fn type_memos_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(listed) = std::fs::read_dir(&at) else { continue };
        for entry in listed {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap_or("");
            let Some(digits) = name.strip_prefix("type-names-") else { continue };
            if digits.len() == 16 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.push(path.clone());
            }
        }
    }
    out.sort();
    out
}

/// A closure entry changed on disk, a byte in its middle flipped with its
/// size and modification time kept (so the cache's meta file still names
/// it), is no entry: its sha256 does not match (`checkClosureEntryRead`),
/// the module is checked again, and the build gives a plain build's
/// bytes, with no mismatch.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_entry_changed_on_disk_is_not_read() {
    let directory = scratch("closure-corrupt");
    let _holder = ClosureHolder::of(&directory);
    closure_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let entries: Vec<PathBuf> = entries_under(&store.join("check"))
        .into_iter()
        .filter(|(_, version)| version == "lsc2-check-cache 11")
        .map(|(path, _)| path)
        .collect();
    assert!(!entries.is_empty(), "no closure entry in the store");
    for entry in &entries {
        let modified = std::fs::metadata(entry).unwrap().modified().unwrap();
        let mut bytes = std::fs::read(entry).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0x5a;
        std::fs::write(entry, &bytes).unwrap();
        std::fs::File::options().write(true).open(entry).unwrap().set_modified(modified).unwrap();
        // The write set the entry's status change time, which its meta file
        // records (compiler/lsc/cache.lsc, `programIdentity`), so the lookup
        // alone would miss: the meta file is made to name the changed file,
        // so only what it holds can tell.
        use std::os::unix::fs::MetadataExt;
        let meta = entry.with_extension("meta");
        let kept = std::fs::read_to_string(&meta).unwrap();
        let info = std::fs::metadata(entry).unwrap();
        let named = format!(
            "{} {} {} {}",
            info.size(),
            info.ino(),
            info.mtime() * 1_000_000_000 + info.mtime_nsec(),
            info.ctime() * 1_000_000_000 + info.ctime_nsec()
        );
        let mut lines: Vec<&str> = kept.split('\n').collect();
        lines[1] = &named;
        std::fs::write(&meta, lines.join("\n")).unwrap();
        // Sealed again, as lsc seals what it writes (cache.lsc,
        // `cacheSealedWrite`), so the meta file's seal does not tell.
        cache_seal::reseal_meta(&meta);
    }
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(!err.contains("its closure job merged"), "{err}");
    assert!(
        said(&second, "lsc build: check closure job of m not read here: its entry does not parse"),
        "{err}"
    );
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
}

/// The library of the link-across tests: `m`, which encodes a struct with
/// a field default and calls its own free function `tally` as a method
/// (`[1, 2, 3].tally()`, a free call while no type of the program has a
/// method of that name), and `n`, which imports `m`. Four roots import
/// both: `main.lsc` and `other.lsc` differ only in their own items;
/// `own.lsc` declares items named as `m`'s own (`tally`, `shown`), which
/// `m` never asks of the root; `meth.lsc` declares a method `tally`, so
/// `m`'s call is a method call there, of `List<int>`, which has none.
#[cfg(target_os = "linux")]
fn link_across_programs(directory: &Path) {
    for dir in ["m", "n"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("m/m.lsc"),
        "import lsc/json\n\npub struct Point:\n  x: int\n  y: int = 2\n\npub fn tally(xs: List<int>) -> int:\n  xs.length()\n\npub fn sum3() -> int:\n  [1, 2, 3].tally()\n\npub fn shown() -> str:\n  r = json.encode<Point>(Point(x: 1))\n  if r is str: return r\n  \"failed\"\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("n/n.lsc"),
        "import m\n\npub fn twice() -> int:\n  m.sum3().add(m.sum3(), saturate)\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\nimport n\n\nfn mine() -> int:\n  5\n\nfn main[log]():\n  log(n.twice().add(mine(), saturate).text())\n  log(m.shown())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import m\nimport n\n\nfn theirs() -> str:\n  \"other\"\n\nfn main[log]():\n  log(theirs())\n  log(m.shown())\n  log(n.twice().text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("own.lsc"),
        "import m\nimport n\n\nfn tally() -> int:\n  7\n\nfn shown() -> str:\n  \"mine\"\n\nfn main[log]():\n  log(n.twice().add(tally(), saturate).text())\n  log(m.shown() + shown())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("meth.lsc"),
        "import m\nimport n\n\nstruct Bag:\n  k: int\n\n  fn tally(self) -> int:\n    self.k\n\nfn main[log]():\n  log(n.twice().add(Bag(k: 1).tally(), saturate).text())\n  log(m.shown())\n",
    )
    .unwrap();
}

/// `runtimeDefaults` resolves `builtByNew` per module strictly within that
/// module's own declarations and imports (`DefaultScope`), rather than by
/// unqualified short struct name across the whole program. Here only the
/// second program has an unrelated module `x` whose `struct Made` defines
/// `fn new`, and both programs have `y`'s `Other` with `fn new` so the
/// `constructors` non-empty read matches. Because `k` and `lib` do not
/// import `x`, `k`'s `Cfg.m` default `Made(n: 1)` stays compile-time in both
/// programs, so the second program hits both `k`'s and `lib`'s closure
/// entries and builds the exact bytes of a build without the store.
#[cfg(target_os = "linux")]
#[test]
fn unrelated_new_constructor_does_not_miss_closure_entries() {
    let directory = scratch("link-across-moved-default");
    let _holder = ClosureHolder::of(&directory);
    for dir in ["k", "lib", "x", "y"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    let files = [
        ("k/k.lsc", "pub struct Made:\n  n: int\n\npub struct Cfg:\n  m: Made = Made(n: 1)\n"),
        ("lib/lib.lsc", "import k\n\npub fn cfg() -> int:\n  k.Cfg().m.n\n"),
        (
            "x/x.lsc",
            "pub struct Made:\n  n: int\n\n  fn new(n: int) -> Made:\n    Self(n: n)\n\npub fn xn() -> int:\n  Made(n: 2).n\n",
        ),
        (
            "y/y.lsc",
            "pub struct Other:\n  n: int\n\n  fn new(n: int) -> Other:\n    Self(n: n)\n\npub fn yn() -> int:\n  Other(n: 3).n\n",
        ),
        (
            "one.lsc",
            "import lib\nimport y\n\nfn main[log]():\n  log(lib.cfg().add(y.yn(), saturate).text())\n",
        ),
        (
            "two.lsc",
            "import lib\nimport y\nimport x\n\nfn main[log]():\n  log(lib.cfg().add(y.yn(), saturate).add(x.xn(), saturate).text())\n",
        ),
    ];
    for (path, body) in files {
        std::fs::write(directory.join(path), body).unwrap();
    }
    let plain = store_build_of(&directory, "two.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "one.lsc", "one", Some(&store), &[]);
    let first_err = text(&first.stderr);
    assert!(first.status.success(), "{first_err}");
    assert!(!link_closure_entries(&store).is_empty(), "the first program kept no closure entry: {first_err}");
    let second = store_build_of(&directory, "two.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    for module in ["k", "lib"] {
        assert!(hits.iter().any(|h| h == module), "{module}'s closure entry was missed: {err}");
    }
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "two bytes: {err}");
}

/// The modules a build linked by replaying another program's entry from
/// the closure store (`link cache hit <name>: its closure entry`).
#[cfg(target_os = "linux")]
fn link_closure_hits(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: link cache hit "))
        .filter_map(|rest| rest.strip_suffix(": its closure entry"))
        .map(str::to_string)
        .collect()
}

/// The closure-store link entries under `dir`.
#[cfg(target_os = "linux")]
fn link_closure_entries(dir: &Path) -> Vec<PathBuf> {
    entries_under(dir)
        .into_iter()
        .filter(|(_, version)| version == "lsc2-link-closure 1")
        .map(|(path, _)| path)
        .collect()
}

/// Two programs of one run share their library modules' links through the
/// run's closure store: the first keeps each library module's entry there
/// under its closure key, and the second, whose own cache home holds
/// nothing, replays `m`'s and `n`'s, with their recorded reads checked, and
/// builds the bytes of a build without any store. The first program takes
/// no such entry (the store is empty), and nothing of the store's goes to
/// a cache home. Under `LSC_LINK_CACHE=verify` each closure entry is linked
/// again and compared, and none differs.
#[cfg(target_os = "linux")]
#[test]
fn two_programs_of_one_run_share_a_modules_link_through_the_closure_store() {
    let directory = scratch("link-across-two-programs");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(link_closure_hits(&first).is_empty(), "the first program hit: {}", text(&first.stderr));
    assert!(
        !link_closure_entries(&store.join("link")).is_empty(),
        "the first program kept no link entry in the store: {}",
        text(&first.stderr)
    );
    assert!(
        link_closure_entries(&directory.join("cache-one")).is_empty(),
        "a closure-store link entry went to the cache home"
    );
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    for module in ["m", "n"] {
        assert!(hits.iter().any(|h| h == module), "{module}'s link from main.lsc was not replayed: {err}");
    }
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    let verified =
        store_build_of(&directory, "other.lsc", "three", Some(&store), &[("LSC_LINK_CACHE", "verify")]);
    let err = text(&verified.stderr);
    assert!(verified.status.success(), "under verify: {err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "verify: other bytes: {err}");
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: link cache verify: "))
        .and_then(|rest| rest.strip_suffix(" kept modules match"))
        .and_then(|count| count.parse::<usize>().ok())
        .unwrap_or(0);
    assert!(matched >= 2, "verify compared {matched} kept modules: {err}");
}

/// Under `LSC_CODEC_PER_MODULE=off` a module's codec entries are named
/// across the program, so no link entry is shared through the closure
/// store: a build with it off takes none of the entries a first program
/// kept there, and asks for none (no closure line), and a first program
/// with it off keeps none there. Each builds the bytes of a build with it
/// off and without any store.
#[cfg(target_os = "linux")]
#[test]
fn with_codecs_named_across_the_program_no_link_goes_through_the_closure_store() {
    let off = [("LSC_CODEC_PER_MODULE", "off")];
    for first_off in [false, true] {
        let directory = scratch(&format!("link-across-codecs-off-{first_off}"));
        let _holder = ClosureHolder::of(&directory);
        link_across_programs(&directory);
        let plain = store_build_of(&directory, "other.lsc", "plain", None, &off);
        assert!(plain.status.success(), "{}", text(&plain.stderr));
        let want = std::fs::read(directory.join("out-plain/out")).unwrap();
        let store = closure_store(&directory, "store", Some(this_owner()));
        let first_env: &[(&str, &str)] = if first_off { &off } else { &[] };
        let first = store_build_of(&directory, "main.lsc", "one", Some(&store), first_env);
        let first_err = text(&first.stderr);
        assert!(first.status.success(), "{first_err}");
        assert_eq!(
            link_closure_entries(&store).is_empty(),
            first_off,
            "first program with the switch off: {first_off}; its closure entries: {first_err}"
        );
        let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &off);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{err}");
        assert!(
            link_closure_hits(&second).is_empty(),
            "a closure entry was taken with the switch off: {err}"
        );
        assert!(
            !err.lines().any(|line| line.starts_with("lsc build: link cache closure ")),
            "the link asked the closure store with the switch off: {err}"
        );
        assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    }
}

/// A root that declares items named as a library module's own (`tally`,
/// `shown` in `m`) still shares that module's link: `m` reads its own
/// names, never the root's, so no read it recorded differs.
#[cfg(target_os = "linux")]
#[test]
fn a_root_that_declares_a_librarys_own_names_still_shares_its_link() {
    let directory = scratch("link-across-own-names");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "own.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "own.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(link_closure_hits(&second).iter().any(|h| h == "m"), "m was linked again: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
}

/// A method name the second program declares (`Bag.tally`) turns `m`'s
/// free call `[1, 2, 3].tally()` into a method call, which `List<int>`
/// lacks: `m`'s recorded lookup of `tally` differs, so its entry is not
/// replayed, and the build fails as a build without the store does. `n`,
/// which asked no such name, still replays.
#[cfg(target_os = "linux")]
#[test]
fn a_method_name_the_second_program_declares_misses_the_module_that_called_it_free() {
    let directory = scratch("link-across-method-name");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "meth.lsc", "plain", None, &[]);
    let plain_err = text(&plain.stderr);
    assert!(!plain.status.success(), "meth.lsc built without the store: {plain_err}");
    let refusal = plain_err
        .lines()
        .find(|line| line.contains("error: unknown method `tally` for `List<int>`"))
        .unwrap_or_else(|| panic!("no refusal of m's call: {plain_err}"))
        .to_string();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "meth.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(!second.status.success(), "meth.lsc built from a replayed entry: {err}");
    assert!(err.lines().any(|line| line == refusal), "not the refusal of a build without the store: {err}");
    let hits = link_closure_hits(&second);
    assert!(!hits.iter().any(|h| h == "m"), "m's entry was replayed: {err}");
    assert!(hits.iter().any(|h| h == "n"), "n's entry was not replayed: {err}");
    assert!(
        err.lines().any(|line| line
            == "lsc build: link cache closure miss m: its read of `tally` differs (a method name)"),
        "no closure miss of m on its read of the method name `tally`: {err}"
    );
}

/// The library of the root-read tests: `vleak` reads a value `limit` and
/// `tleak` a type `Widget` that no module of its closure has, and `plain`
/// reads neither. `badv.lsc` and `badt.lsc` have no such item either, so
/// they fail in their check, after their link kept each module's closure
/// entry; `val.lsc` declares a `limit` and `typ.lsc` a `Widget`, which
/// `vleak` and `tleak` may not use (a module never reads the root's
/// items). `one.lsc` declares nothing of the kind, and `made.lsc` a struct
/// with `fn new`, the program's only one.
#[cfg(target_os = "linux")]
fn link_across_root_reads(directory: &Path) {
    for dir in ["vleak", "tleak", "plain"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(directory.join("vleak/vleak.lsc"), "pub fn get() -> int:\n  limit.add(1, saturate)\n")
        .unwrap();
    std::fs::write(directory.join("tleak/tleak.lsc"), "pub fn wrap(w: Widget) -> Widget:\n  w\n").unwrap();
    std::fs::write(
        directory.join("plain/plain.lsc"),
        "pub fn twice(x: int) -> int:\n  x.add(x, saturate)\n\npub fn run() -> int:\n  twice(4)\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("badv.lsc"),
        "import plain\nimport vleak\n\nfn main[log]():\n  log(vleak.get().add(plain.run(), saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("badt.lsc"),
        "import plain\nimport tleak\n\nfn main[log]():\n  log(plain.run().text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("val.lsc"),
        "import plain\nimport vleak\n\nconst limit = 3\n\nfn main[log]():\n  log(vleak.get().add(plain.run(), saturate).add(limit, saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("typ.lsc"),
        "import plain\nimport tleak\n\nstruct Widget:\n  k: int\n\nfn main[log]():\n  log(plain.run().add(Widget(k: 1).k, saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("one.lsc"),
        "import plain\n\nfn main() -> int in 0..255:\n  if plain.run() == 8: 0 else: 1\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("made.lsc"),
        "import plain\n\nstruct Made:\n  n: int\n\n  fn new(n: int) -> Made:\n    Self(n: n)\n\nfn main() -> int in 0..255:\n  if Made(n: 1).n.add(plain.run(), saturate) == 9: 0 else: 1\n",
    )
    .unwrap();
}

/// A module whose link asked the root for a value or a type it does not
/// have (`limit` in `vleak`, `Widget` in `tleak`) keeps its closure entry
/// with that read, even from a build that then fails in its check; a
/// second program whose root declares that item misses the entry on that
/// read, and its link refuses the module's use of the root's item as a
/// build without the store does. Taken, the entry would let the module
/// use it. (The link stops at that refusal, before the build logs its
/// link's hits and misses: link_across.test.lsc checks the miss's line.)
#[cfg(target_os = "linux")]
#[test]
fn a_value_or_type_the_second_root_declares_misses_the_module_that_asked_the_root_for_it() {
    for (first_root, root, module, name) in
        [("badv.lsc", "val.lsc", "vleak", "limit"), ("badt.lsc", "typ.lsc", "tleak", "Widget")]
    {
        let directory = scratch(&format!("link-across-root-{name}"));
        let _holder = ClosureHolder::of(&directory);
        link_across_root_reads(&directory);
        let plain = store_build_of(&directory, root, "plain", None, &[]);
        let plain_err = text(&plain.stderr);
        assert!(!plain.status.success(), "{root} built without the store: {plain_err}");
        let opening =
            format!("error: `{name}` is not defined in module `{module}`: it belongs to the root module");
        let refusal = plain_err
            .lines()
            .find(|line| line.contains(&opening))
            .unwrap_or_else(|| panic!("no refusal of {module}'s `{name}` without the store: {plain_err}"))
            .to_string();
        let store = closure_store(&directory, "store", Some(this_owner()));
        let first = store_build_of(&directory, first_root, "one", Some(&store), &[]);
        let first_err = text(&first.stderr);
        assert!(!first.status.success(), "{first_root} built: {first_err}");
        assert!(
            first_err.lines().any(|line| line.contains("error:") && line.contains(&format!("`{name}`"))),
            "{first_root} did not fail on `{name}` in its check: {first_err}"
        );
        assert!(!link_closure_entries(&store).is_empty(), "{first_root} kept no closure entry: {first_err}");
        let second = store_build_of(&directory, root, "two", Some(&store), &[]);
        let err = text(&second.stderr);
        assert!(!second.status.success(), "{root} built from a replayed entry: {err}");
        assert!(err.lines().any(|line| line == refusal), "{root}: not the refusal {refusal:?}: {err}");
        assert!(
            !link_closure_hits(&second).iter().any(|h| h == module),
            "{module}'s entry was replayed: {err}"
        );
    }
}

/// A struct with `fn new` that only a second program has gives the
/// linker's constructors their first entry: `plain`'s link checked that
/// table only where it has one, so its closure entry, which recorded it
/// empty, is not taken, and the build gives the bytes of a build without
/// any store. (The entry would give the same bytes: no constructor
/// outside a module's closure takes its calls.)
#[cfg(target_os = "linux")]
#[test]
fn a_constructor_only_the_second_program_has_misses_on_whether_the_table_has_any_entry() {
    let directory = scratch("link-across-root-some");
    let _holder = ClosureHolder::of(&directory);
    link_across_root_reads(&directory);
    let plain = store_build_of(&directory, "made.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "one.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "made.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(!link_closure_hits(&second).iter().any(|h| h == "plain"), "plain's entry was replayed: {err}");
    let miss = "lsc build: link cache closure miss plain: its read of `constructors` differs (whether a table has any entry)";
    assert!(err.lines().any(|line| line == miss), "no line {miss:?}: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "made bytes: {err}");
}

/// The library of the method-call tests: `kit`, whose `build` takes a
/// receiver block of `Sheet`, whose method `cell` has a default, and
/// `shared`, which imports `kit` and calls methods by name: `c.tally(2)`,
/// filled with `Counter.tally`'s default, `c.shift(high: 1, low: 2)`, put
/// in `Counter.shift`'s order, and `.cell(5)`, an item of `kit.build`'s
/// receiver block, filled by `Sheet`'s method. `main.lsc` declares no
/// other method; `fill.lsc` declares a `tally` that fills `step` with
/// another default (one that takes `c.tally(2)` as written, filling
/// nothing, would no longer stop the fill) and
/// `order.lsc` a `shift` that takes the labels in another order, so
/// `shared`'s calls are filled or ordered by neither there (and the typer
/// refuses them); `far.lsc` declares a `tally`, a `shift` and a `cell` that
/// take none of `shared`'s calls, which change nothing there.
#[cfg(target_os = "linux")]
fn link_across_method_calls(directory: &Path) {
    for dir in ["kit", "shared"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("kit/kit.lsc"),
        "pub struct Sheet:\n  rows: int\n\n  fn cell(self, value: int, width: int = 2) -> int:\n    value.add(width, saturate)\n\npub fn build(body: (.Sheet) -> List<int>) -> List<int>:\n  body(Sheet(rows: 0))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("shared/shared.lsc"),
        "import kit\n\npub struct Counter:\n  n: int\n\n  fn tally(self, by: int, step: int = 3) -> int:\n    self.n.add(by, saturate).add(step, saturate)\n\n  fn shift(self, low: int, high: int) -> int:\n    self.n.add(low, saturate).sub(high, saturate)\n\npub fn count() -> int:\n  c = Counter(n: 1)\n  c.tally(2)\n\npub fn moved() -> int:\n  c = Counter(n: 1)\n  c.shift(high: 1, low: 2)\n\npub fn cells() -> int:\n  xs = kit.build():\n    .cell(5)\n  xs.length().add(xs.get(0) ?: 0, saturate)\n",
    )
    .unwrap();
    let uses = "  log(shared.count().text())\n  log(shared.moved().text())\n  log(shared.cells().text())\n";
    std::fs::write(directory.join("main.lsc"), format!("import shared\n\nfn main[log]():\n{uses}")).unwrap();
    std::fs::write(
        directory.join("fill.lsc"),
        format!(
            "import shared\n\nstruct Other:\n  k: int\n\n  fn tally(self, by: int, step: int = 4) -> int:\n    self.k.add(by, saturate).add(step, saturate)\n\nfn main[log]():\n  log(Other(k: 1).tally(2, step: 4).text())\n{uses}"
        ),
    )
    .unwrap();
    std::fs::write(
        directory.join("order.lsc"),
        format!(
            "import shared\n\nstruct Other:\n  k: int\n\n  fn shift(self, high: int, low: int) -> int:\n    self.k.add(high, saturate).sub(low, saturate)\n\nfn main[log]():\n  log(Other(k: 1).shift(high: 1, low: 2).text())\n{uses}"
        ),
    )
    .unwrap();
    std::fs::write(
        directory.join("far.lsc"),
        format!(
            "import shared\n\nstruct Other:\n  k: int\n\n  fn tally(self) -> int:\n    self.k\n\n  fn shift(self) -> int:\n    self.k\n\n  fn cell(self) -> int:\n    self.k\n\nfn main[log]():\n  o = Other(k: 1)\n  log(o.tally().add(o.shift(), saturate).add(o.cell(), saturate).text())\n{uses}"
        ),
    )
    .unwrap();
}

/// A method of a name `shared` calls by name, which a second program
/// declares, so that the call's label plan changes there (no default
/// fills `c.tally(2)`, or the labels of `c.shift(high: 1, low: 2)` stay
/// as written), misses `shared`'s closure entry on that call's recorded
/// read, and the build fails as a build without the store does. `kit`,
/// which calls no such method, still takes its entry.
#[cfg(target_os = "linux")]
#[test]
fn a_method_that_changes_a_shared_calls_label_plan_misses_its_closure_entry() {
    for (root, method) in [("fill.lsc", "tally"), ("order.lsc", "shift")] {
        let directory = scratch(&format!("link-across-plan-{method}"));
        let _holder = ClosureHolder::of(&directory);
        link_across_method_calls(&directory);
        let plain = store_build_of(&directory, root, "plain", None, &[]);
        let plain_err = text(&plain.stderr);
        assert!(!plain.status.success(), "{root} built without the store: {plain_err}");
        let refusals: Vec<&str> = plain_err.lines().filter(|line| line.contains("error:")).collect();
        assert!(!refusals.is_empty(), "no refusal of {root} without the store: {plain_err}");
        let store = closure_store(&directory, "store", Some(this_owner()));
        let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
        assert!(first.status.success(), "{}", text(&first.stderr));
        let second = store_build_of(&directory, root, "two", Some(&store), &[]);
        let err = text(&second.stderr);
        assert!(!second.status.success(), "{root} built from a replayed entry: {err}");
        for refusal in &refusals {
            assert!(err.lines().any(|line| line == *refusal), "{root}: not the refusal {refusal:?}: {err}");
        }
        let hits = link_closure_hits(&second);
        assert!(!hits.iter().any(|h| h == "shared"), "{root}: shared's entry was replayed: {err}");
        assert!(hits.iter().any(|h| h == "kit"), "{root}: kit's entry was not replayed: {err}");
        let miss = format!("`{method}` differs (a call of a method of that name)");
        assert!(
            err.lines().any(|line| line.starts_with("lsc build: link cache closure miss shared: ")
                && line.contains(&miss)),
            "{root}: no closure miss of shared naming `{method}`: {err}"
        );
    }
}

/// Methods of the names `shared` calls (`tally`, `shift`, `cell`), on a
/// type of a second program's own, that take none of its calls change no
/// call's block receiver or label plan: `shared` takes its closure entry,
/// with its recorded reads the same, and the build gives the bytes of a
/// build without any store.
#[cfg(target_os = "linux")]
#[test]
fn a_method_of_the_same_name_that_takes_none_of_a_shared_calls_still_shares_its_link() {
    let directory = scratch("link-across-far-method");
    let _holder = ClosureHolder::of(&directory);
    link_across_method_calls(&directory);
    let plain = store_build_of(&directory, "far.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "far.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    for module in ["shared", "kit"] {
        assert!(hits.iter().any(|h| h == module), "{module}'s link was not replayed: {err}");
    }
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "far bytes: {err}");
}

/// A `.` item's method found by its receiver block's type (`.cell(5)` of
/// `kit.build`'s `Sheet`): that type is of a module the caller's closure
/// holds, so a second program whose `Sheet.cell` differs (another default
/// here) has another `kit`, and `shared`'s closure entry is not taken; the
/// build gives the bytes of a build without any store.
#[cfg(target_os = "linux")]
#[test]
fn a_changed_method_of_a_receiver_blocks_type_misses_the_callers_closure_entry() {
    let directory = scratch("link-across-owned-method");
    let _holder = ClosureHolder::of(&directory);
    link_across_method_calls(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    edit(&directory, "kit/kit.lsc", "width: int = 2", "width: int = 4");
    let plain = store_build_of(&directory, "main.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let second = store_build_of(&directory, "main.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    assert!(
        !hits.iter().any(|h| h == "shared" || h == "kit"),
        "a changed kit's entries were replayed: {err}"
    );
    assert!(
        err.lines().any(|line| line.starts_with("lsc build: link cache closure miss shared: ")),
        "no closure miss of shared: {err}"
    );
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "bytes: {err}");
}

/// Two roots over a module `lib` whose functions' parameters have
/// defaults, one of them a constant of `kit`, and a module `acc` whose
/// method calls fill a default of its own method: the link appends each
/// default's literal past the joined program's nodes, module by module,
/// and `big.lsc` imports first a module with more defaults of `kit.step` than
/// `small.lsc`'s (`a_many`, `a_few`), so the two programs put `lib`'s and
/// `acc`'s literals at other ids.
#[cfg(target_os = "linux")]
fn link_across_defaults(directory: &Path) {
    for dir in ["kit", "lib", "acc", "a_few", "a_many"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    let few = "import kit\n\npub fn few(a: int = kit.step) -> int:\n  a\n";
    std::fs::write(directory.join("a_few/a_few.lsc"), few).unwrap();
    let mut many = String::from("import kit\n\n");
    for i in 0..12 {
        many.push_str(&format!(
            "pub fn many{i}(a: int = kit.step, b: int = kit.step) -> int:\n  a.add(b, saturate)\n\n"
        ));
    }
    std::fs::write(directory.join("a_many/a_many.lsc"), many).unwrap();
    std::fs::write(
        directory.join("acc/acc.lsc"),
        "import kit\n\npub struct Acc:\n  n: int\n\n  fn bump(self, x: int, by: int = kit.step) -> int:\n    self.n.add(x, saturate).add(by, saturate)\n\n  fn twice(self) -> int:\n    self.bump(1).add(self.bump(3), saturate)\n\npub fn run(n: int) -> int:\n  Acc(n: n).twice()\n",
    )
    .unwrap();
    std::fs::write(directory.join("kit/kit.lsc"), "pub const step = 3\n").unwrap();
    std::fs::write(
        directory.join("lib/lib.lsc"),
        "import kit\n\npub fn scaled(x: int, by: int = kit.step) -> int:\n  x.add(by, saturate)\n\npub fn twice(x: int, by: int = 2) -> int:\n  x.add(by, saturate).add(by, saturate)\n",
    )
    .unwrap();
    let uses = "  log(lib.scaled(1).add(lib.twice(1), saturate).add(acc.run(4), saturate).text())\n";
    let small = "import a_few\nimport acc\nimport lib\n\nfn main[log]():\n  log(a_few.few().text())\n";
    std::fs::write(directory.join("small.lsc"), format!("{small}{uses}")).unwrap();
    let mut big = String::from("import a_many\nimport acc\nimport lib\n\n");
    for i in 0..12 {
        big.push_str(&format!(
            "fn extra{i}(a: int = {i}) -> int:\n  [a, {i}, a.add({i}, saturate)].length()\n\n"
        ));
    }
    big.push_str(&format!(
        "fn main[log]():\n  log(extra0().add(extra11(), saturate).add(a_many.many3(), saturate).text())\n{uses}"
    ));
    std::fs::write(directory.join("big.lsc"), big).unwrap();
}

/// A parameter's default that the link appends is keyed in its module's
/// closure key by where its module's link put it (the module, the pass,
/// which of the module's sections, how far in) and by its content, not by
/// its id in the joined program: a second program with more nodes before
/// it still takes `lib`'s closure entry, and builds a plain build's bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_parameter_default_the_link_appends_elsewhere_in_another_program_still_shares_its_link() {
    let directory = scratch("link-across-default-moved");
    let _holder = ClosureHolder::of(&directory);
    link_across_defaults(&directory);
    let plain = store_build_of(&directory, "big.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "small.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "big.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    assert!(hits.iter().any(|h| h == "lib"), "lib's link was not replayed: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "big bytes: {err}");
}

/// A method call that fills a default (`self.bump(1)`, whose `by` is
/// `kit.step`)
/// reads the default's literal, which the link appended: its recorded
/// read writes that id by where the link put it, not by its id in the
/// joined program, so a second program that appends more before it still
/// takes `acc`'s closure entry, and builds a plain build's bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_method_call_that_fills_a_default_the_link_appends_elsewhere_still_shares_its_link() {
    let directory = scratch("link-across-default-read");
    let _holder = ClosureHolder::of(&directory);
    link_across_defaults(&directory);
    let plain = store_build_of(&directory, "big.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "small.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "big.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    assert!(hits.iter().any(|h| h == "acc"), "acc's link was not replayed: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "big bytes: {err}");
}

/// The same place with other content: `kit.step` changes from 3 to 5, so
/// `lib`'s default literal is the same node of the same section of `lib`'s
/// link, at the same id even, with another value. `lib`'s closure entry is
/// not taken, and the build gives the bytes of a build without any store.
#[cfg(target_os = "linux")]
#[test]
fn a_parameter_default_at_the_same_place_with_other_content_misses_its_closure_entry() {
    let directory = scratch("link-across-default-other");
    let _holder = ClosureHolder::of(&directory);
    link_across_defaults(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "small.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    edit(&directory, "kit/kit.lsc", "pub const step = 3", "pub const step = 5");
    let plain = store_build_of(&directory, "small.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let second = store_build_of(&directory, "small.lsc", "two", Some(&store), &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    let hits = link_closure_hits(&second);
    assert!(!hits.iter().any(|h| h == "lib"), "lib's entry was replayed with another default: {err}");
    assert!(
        err.lines().any(|line| line.starts_with("lsc build: link cache closure miss lib: ")),
        "no closure miss of lib: {err}"
    );
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "bytes: {err}");
}

/// The kill switch and a build without a store: under `LSC_LINK_ACROSS=off`
/// a build with the store replays no closure entry and keeps none, and a
/// build without a store reads none; both give the bytes of a plain build.
#[cfg(target_os = "linux")]
#[test]
fn the_link_across_kill_switch_and_a_storeless_build_take_no_closure_entry() {
    let directory = scratch("link-across-off");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let off_store = closure_store(&directory, "off", Some(this_owner()));
    let off_first =
        store_build_of(&directory, "main.lsc", "off-one", Some(&off_store), &[("LSC_LINK_ACROSS", "off")]);
    assert!(off_first.status.success(), "{}", text(&off_first.stderr));
    assert!(link_closure_entries(&off_store).is_empty(), "a link entry was kept in the store under off");
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert!(!link_closure_entries(&store.join("link")).is_empty(), "no link entry in the store");
    let off = store_build_of(&directory, "other.lsc", "two", Some(&store), &[("LSC_LINK_ACROSS", "off")]);
    let err = text(&off.stderr);
    assert!(off.status.success(), "{err}");
    assert!(link_closure_hits(&off).is_empty(), "a closure entry was replayed under off: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "off: other bytes: {err}");
    let storeless = store_build_of(&directory, "other.lsc", "one", None, &[]);
    let err = text(&storeless.stderr);
    assert!(storeless.status.success(), "{err}");
    assert!(link_closure_hits(&storeless).is_empty(), "a storeless build replayed a closure entry: {err}");
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "storeless: other bytes: {err}");
    for cache in ["cache-one", "cache-two", "cache-off-one"] {
        assert!(link_closure_entries(&directory.join(cache)).is_empty(), "a closure link entry in {cache}");
    }
}

/// R2 (144RTW) for the link: a build whose link takes closure entries and
/// whose check takes none keeps nothing in its cache home from the first
/// taken: no link entry (the taken ones included, and those of modules
/// linked before them), lowered module, key memo, encode pack, side or
/// family, units entry, executable, type memo, codec tree pointer or kept
/// codecs; by default (`LSC_CODEC_WALK_ACROSS`, c1a) it keeps the codecs'
/// tree, its pointers and their walk kept by content alone, which are keyed
/// by all they read and hold no module's slot. A later build of the same
/// program in that cache home without the store finds nothing a closure
/// entry made, links every module itself, and builds a plain build's
/// bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_build_whose_link_takes_a_closure_entry_keeps_nothing_in_its_cache_home() {
    let directory = scratch("link-across-home");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let plain_versions = versions_under(&directory.join("cache-plain"));
    assert!(
        plain_versions.contains_key("lsc2-link-cache 1") && plain_versions.contains_key("lsc2-lower-cache 1"),
        "a build without the store keeps no link entry or lowered module: {plain_versions:?}"
    );
    // `m`'s `json.encode<Point>` gives the program codecs, whose tree
    // pointer and kept link a build without the store keeps too.
    assert!(
        plain_versions.contains_key("lsc2-codec-pointer 1")
            && plain_versions.contains_key("lsc2-codec-kept 6"),
        "a build without the store keeps no codec tree pointer or kept codecs: {plain_versions:?}"
    );
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    // Under `LSC_CODEC_WALK_ACROSS=off` the cache home keeps nothing; by
    // default (c1a, codec_kept.lsc) it keeps the codecs' tree, its
    // pointers and their walk kept by content, whose keys hold all they
    // read, and nothing else.
    for (cache, walk) in [("two", Some("off")), ("three", None)] {
        // The check's closure entries go, and so do the executable and
        // units the store keeps, so the build's closure hits are its
        // link's alone, and its link's entries are what a cache home would
        // keep.
        let _ = std::fs::remove_dir_all(store.join("check"));
        let _ = std::fs::remove_dir_all(store.join("build"));
        let env: Vec<(&str, &str)> = walk.map(|w| ("LSC_CODEC_WALK_ACROSS", w)).into_iter().collect();
        let second = store_build_of(&directory, "other.lsc", cache, Some(&store), &env);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{cache}: {err}");
        assert!(!link_closure_hits(&second).is_empty(), "{cache}: the link took no closure entry: {err}");
        assert!(!err.contains("its closure job"), "{cache}: the check took a closure hit: {err}");
        assert!(
            std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() == want,
            "{cache}: other bytes: {err}"
        );
        let home = versions_under(&directory.join(format!("cache-{cache}")));
        for version in [
            "lsc2-link-cache 1",
            "lsc2-lower-cache 1",
            "lsc2-lower-g-marker 1",
            "lsc2-lower-key-memo 1",
            "lsc2-lower-module-key 1",
            "lsc2-encode-pack 2",
            "lsc2-encode-side 1",
            "lsc2-encode-family 2",
            "lsc2-units-cache 2",
            "lsc2-build-cache 1",
        ] {
            assert!(
                !home.contains_key(version),
                "{cache}: the cache home keeps {version} after a link closure hit: {home:?}"
            );
        }
        for version in ["lsc2-codec-pointer 1", "lsc2-codec-kept 6"] {
            assert_eq!(
                home.contains_key(version),
                walk.is_none(),
                "{cache}: {version} after a link closure hit: {home:?}: {err}"
            );
        }
        let memos = type_memos_under(&directory.join(format!("cache-{cache}")));
        assert!(
            memos.is_empty(),
            "{cache}: the cache home keeps a type memo after a link closure hit: {memos:?}"
        );
        let after = store_build_of(&directory, "other.lsc", cache, None, &[]);
        let err = text(&after.stderr);
        assert!(after.status.success(), "{cache}: {err}");
        assert!(
            link_closure_hits(&after).is_empty(),
            "{cache}: a storeless build took a closure entry: {err}"
        );
        let read: Vec<&str> =
            err.lines().filter(|line| line.starts_with("lsc build: link cache hit ")).collect();
        assert!(
            read.is_empty(),
            "{cache}: the storeless build took link entries from the cache home: {read:?}"
        );
        assert!(
            std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() == want,
            "{cache}: storeless: other bytes: {err}"
        );
    }
}

/// R7 and R10 (144RTW) for the link: a closure entry the sample draws (one
/// key in 50, or the modules `LSC_TEST_CHECK_DRAW` names) is taken and its
/// module linked again, and the two compared; where they are the same the
/// build goes on with a plain build's bytes. Where they differ (forced
/// here by `LSC_TEST_CHECK_VERIFY=link-differ:m`) the build fails with
/// lsc's own error, one `LSC_CLOSURE_MISMATCH` line and exit status 6, and
/// writes no executable and the store's trip file, so a later build of the
/// run takes no closure entry and builds a plain build's bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_link_entry_that_differs_from_linking_it_again_exits_6_and_trips_the_store() {
    let directory = scratch("link-across-mismatch");
    let _holder = ClosureHolder::of(&directory);
    link_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let drawn = store_build_of(&directory, "other.lsc", "two", Some(&store), &[("LSC_TEST_CHECK_DRAW", "m")]);
    let err = text(&drawn.stderr);
    assert!(drawn.status.success(), "{err}");
    assert!(link_closure_hits(&drawn).iter().any(|h| h == "m"), "m's closure entry was not taken: {err}");
    assert!(
        said(&drawn, "lsc build: link cache closure compared m: the same as linking it again"),
        "m's closure entry was not compared: {err}"
    );
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "drawn: other bytes: {err}");
    // The executable the drawn build kept in the store's `build` folder
    // would serve the next build of the program whole, with no link.
    std::fs::remove_dir_all(store.join("build")).unwrap();
    let differs = store_build_of(
        &directory,
        "other.lsc",
        "three",
        Some(&store),
        &[("LSC_TEST_CHECK_VERIFY", "link-differ:m")],
    );
    let err = text(&differs.stderr);
    assert_eq!(differs.status.code(), Some(6), "{err}");
    assert_eq!(
        err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=m run=")).count(),
        1,
        "{err}"
    );
    assert!(err.contains("error: lsc's closure store: the closure link entry of m differs"), "{err}");
    assert!(!directory.join("out-three/out").exists(), "an executable was written: {err}");
    assert!(store.join("closure-off").exists(), "no trip file: {err}");
    let after = store_build_of(&directory, "other.lsc", "four", Some(&store), &[]);
    let err = text(&after.stderr);
    assert!(after.status.success(), "{err}");
    let refusals = closure_refusals(&after);
    assert_eq!(refusals.len(), 1, "{err}");
    assert!(refusals[0].contains("closure-off is there"), "{refusals:?}");
    assert!(link_closure_hits(&after).is_empty(), "a closure entry was taken after the trip: {err}");
    assert!(std::fs::read(directory.join("out-four/out")).unwrap() == want, "after: other bytes: {err}");
}

/// A module's line place (`linkLinePlaces`, link_across.lsc) ends at its own
/// `unitEnd(unit)`, never at the next loaded module's `first_line` or
/// `linkPlaceOpen()`: a multi-file library module (`leaf`, slotted line
/// layout) stored when it is not the last loaded module (`non_last.lsc`) and
/// drawn when it is the last loaded module (`as_last.lsc`), and the reverse,
/// both match linking it again with no `LSC_CLOSURE_MISMATCH` and build a
/// plain build's bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_link_entry_matches_whether_the_module_is_last_loaded_or_not() {
    let directory = scratch("link-across-last-loaded");
    let _holder = ClosureHolder::of(&directory);
    for dir in ["leaf", "head", "tail"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("leaf/a.lsc"),
        "pub struct Row:\n  name: str\n  tag: str = \"\"\n\npub fn rows() -> List<Row>:\n  [Row(name: \"one\"), Row(name: \"two\", tag: \"b\")]\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("leaf/b.lsc"),
        "const table = \"a b c\"\n\npub fn parts() -> List<str>:\n  if table == \"\": return []\n  table.split(\" \")\n",
    )
    .unwrap();
    std::fs::write(directory.join("head/head.lsc"), "pub fn h() -> int:\n  10\n").unwrap();
    std::fs::write(directory.join("tail/tail.lsc"), "pub fn t() -> int:\n  20\n").unwrap();
    std::fs::write(
        directory.join("non_last.lsc"),
        "import leaf\nimport tail\n\nfn main[log]():\n  log(leaf.rows().length().add(leaf.parts().length(), saturate).add(tail.t(), saturate))\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("as_last.lsc"),
        "import head\nimport leaf\n\nfn main[log]():\n  log(head.h().add(leaf.rows().length(), saturate).add(leaf.parts().length(), saturate))\n",
    )
    .unwrap();
    let plain_last = store_build_of(&directory, "as_last.lsc", "plain-last", None, &[]);
    assert!(plain_last.status.success(), "{}", text(&plain_last.stderr));
    let want_last = std::fs::read(directory.join("out-plain-last/out")).unwrap();
    let plain_non_last = store_build_of(&directory, "non_last.lsc", "plain-non-last", None, &[]);
    assert!(plain_non_last.status.success(), "{}", text(&plain_non_last.stderr));
    let want_non_last = std::fs::read(directory.join("out-plain-non-last/out")).unwrap();

    // Stored as non-last, drawn as last (the exact shape of a last-loaded
    // module hitting a store entry from a program with modules after it).
    let store_a = closure_store(&directory, "store-a", Some(this_owner()));
    let first_a = store_build_of(&directory, "non_last.lsc", "a1", Some(&store_a), &[]);
    assert!(first_a.status.success(), "{}", text(&first_a.stderr));
    let drawn_a =
        store_build_of(&directory, "as_last.lsc", "a2", Some(&store_a), &[("LSC_TEST_CHECK_DRAW", "leaf")]);
    let err_a = text(&drawn_a.stderr);
    assert!(drawn_a.status.success(), "non-last -> last failed: {err_a}");
    assert!(link_closure_hits(&drawn_a).iter().any(|h| h == "leaf"), "leaf not taken: {err_a}");
    assert!(
        said(&drawn_a, "lsc build: link cache closure compared leaf: the same as linking it again"),
        "leaf not compared: {err_a}"
    );
    assert!(!err_a.contains("LSC_CLOSURE_MISMATCH"), "{err_a}");
    assert!(std::fs::read(directory.join("out-a2/out")).unwrap() == want_last, "a2 bytes: {err_a}");

    // Reverse: stored as last, drawn as non-last.
    let store_b = closure_store(&directory, "store-b", Some(this_owner()));
    let first_b = store_build_of(&directory, "as_last.lsc", "b1", Some(&store_b), &[]);
    assert!(first_b.status.success(), "{}", text(&first_b.stderr));
    let drawn_b =
        store_build_of(&directory, "non_last.lsc", "b2", Some(&store_b), &[("LSC_TEST_CHECK_DRAW", "leaf")]);
    let err_b = text(&drawn_b.stderr);
    assert!(drawn_b.status.success(), "last -> non-last failed: {err_b}");
    assert!(link_closure_hits(&drawn_b).iter().any(|h| h == "leaf"), "leaf not taken: {err_b}");
    assert!(
        said(&drawn_b, "lsc build: link cache closure compared leaf: the same as linking it again"),
        "leaf not compared: {err_b}"
    );
    assert!(!err_b.contains("LSC_CLOSURE_MISMATCH"), "{err_b}");
    assert!(std::fs::read(directory.join("out-b2/out")).unwrap() == want_non_last, "b2 bytes: {err_b}");
}

/// The programs of the codecs' walk kept by content (codec_kept.lsc,
/// `codecWalkPartsText`): `main` and `other` request the same codecs of
/// `shapes`' types in the same order, so their codec text is the same;
/// `padded` requests them in that order too, with `pad` before `shapes`,
/// so `shapes` (and lsc/json) sit at other module indexes; `flip` requests
/// them in the other order, with `pad` too.
#[cfg(target_os = "linux")]
fn codec_walk_programs(directory: &Path) {
    for (module, body) in [("shapes", CODEC_ROOTS_SHAPES), ("pad", "pub fn pad() -> int:\n  7\n")] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
    }
    let point = "  p = json.encode<shapes.Point>(shapes.Point(x: 1))\n  if p is str: log(p)\n";
    let tag = "  t = json.encode<shapes.Tag>(shapes.Tag(name: \"t\"))\n  if t is str: log(t)\n";
    let plain = "import lsc/json\nimport shapes\n\nfn main[log]():\n";
    let padded = "import lsc/json\nimport pad\nimport shapes\n\nfn main[log]():\n  log(pad.pad())\n";
    for (name, text) in [
        ("main.lsc", format!("{plain}{point}{tag}")),
        ("other.lsc", format!("{plain}  log(\"other\")\n{point}{tag}  log(2)\n")),
        ("padded.lsc", format!("{padded}{point}{tag}")),
        ("flip.lsc", format!("{padded}{tag}{point}")),
    ] {
        std::fs::write(directory.join(name), text).unwrap();
    }
}

/// What a build said of the json codecs' kept link
/// (`lsc build: link cache codecs: <said>`, codec_kept.lsc,
/// `codecKeptLogLine`), whole.
#[cfg(target_os = "linux")]
fn codec_walk_said(output: &Output) -> Option<String> {
    text(&output.stderr)
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: link cache codecs: "))
        .map(str::to_string)
}

/// The closure store's sample pinned to draw nothing, so a test's line
/// does not hang on whether its key is the one in 50 drawn.
#[cfg(target_os = "linux")]
const DRAW_NONE: (&str, &str) = ("LSC_TEST_CHECK_DRAW", "none");

/// c1a: the json codecs' walk is kept by what it reads, so a second program
/// of a run whose codec requests are the first's takes the first's walk
/// from the shared cache home (`kept (by content)`), though its own program
/// path, root and module slots differ, and builds the bytes of a build
/// without any store. The first program, with nothing to take, walks and
/// keeps its walk by content.
#[cfg(target_os = "linux")]
#[test]
fn a_second_program_with_the_same_codecs_takes_the_codecs_walk_by_content() {
    let directory = scratch("codec-walk-two-programs");
    let _holder = ClosureHolder::of(&directory);
    codec_walk_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    let said = codec_walk_said(&first).unwrap_or_default();
    assert!(said.starts_with("linked (") && said.ends_with(", kept by content"), "first: {said}: {err}");
    for (name, cache) in [("other.lsc", "one"), ("padded.lsc", "one")] {
        let plain = store_build_of(&directory, name, &format!("plain-{cache}-{name}"), None, &[]);
        assert!(plain.status.success(), "{}", text(&plain.stderr));
        let want = std::fs::read(directory.join(format!("out-plain-{cache}-{name}/out"))).unwrap();
        let second = store_build_of(&directory, name, cache, Some(&store), &[DRAW_NONE]);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{name}: {err}");
        assert_eq!(codec_walk_said(&second).as_deref(), Some("kept (by content)"), "{name}: {err}");
        assert!(
            std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() == want,
            "{name}: other bytes: {err}"
        );
    }
}

/// c1a: two roots that request the same codec types in the opposite order,
/// with `shapes` at another module index in the second, take no walk that
/// is not theirs. The codecs keep each module's requests in the order it
/// makes them (json_codec.lsc, `codecRequestsInModuleOrder`), so the
/// second's codecs are other text: no kept tree is theirs (`parsed`). The
/// walk is looked up early, before the link writes the text
/// (tree_cache.lsc, `codecTreesFor`), by the tree key the home pointer
/// names, the first's, so the lookup finds the first's entry, the only one
/// in the home, and its key's `source` part refuses it (`linked (key:
/// source)`, a reason only a found entry gives: codec_kept.lsc,
/// `codecKeptMoved`). This pins that the order reaches the text and that
/// the key refuses another text's walk. In both namings only `source`
/// differs: by count the aliases are numbered in one order in both
/// programs, and by type they are declared in the bodies' order, by name
/// (json_codec.lsc, `writeCodecs`), so lsc/json declares them alike and
/// its member row matches; declared in request order, the row would differ
/// by order alone (`key: source, members`). The second's build is the bytes
/// of a build without any store, and under `LSC_CODEC_WALK_ACROSS=verify`
/// nothing differs. (Same text with a shared module at another index,
/// which does take, is `padded` in
/// `a_second_program_with_the_same_codecs_takes_the_codecs_walk_by_content`.)
#[cfg(target_os = "linux")]
#[test]
fn two_roots_requesting_codecs_in_other_orders_take_no_wrong_walk() {
    for (mode, naming) in [("type", None), ("count", Some(("LSC_CODEC_NAMES", "count")))] {
        let directory = scratch(&format!("codec-walk-other-orders-{mode}"));
        let _holder = ClosureHolder::of(&directory);
        codec_walk_programs(&directory);
        let env: Vec<(&str, &str)> = naming.into_iter().collect();
        let mut drawn = env.clone();
        drawn.push(DRAW_NONE);
        let mut verify = drawn.clone();
        verify.push(("LSC_CODEC_WALK_ACROSS", "verify"));
        let plain = store_build_of(&directory, "flip.lsc", "plain", None, &env);
        assert!(plain.status.success(), "{mode}: {}", text(&plain.stderr));
        let want = std::fs::read(directory.join("out-plain/out")).unwrap();
        let store = closure_store(&directory, "store", Some(this_owner()));
        let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &drawn);
        let err = text(&first.stderr);
        assert!(first.status.success(), "{mode}: {err}");
        let kept = codec_walk_said(&first).unwrap_or_default();
        assert!(kept.ends_with(", kept by content"), "{mode}: the first kept no walk: {kept}: {err}");
        let second = store_build_of(&directory, "flip.lsc", "one", Some(&store), &drawn);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{mode}: {err}");
        assert!(
            said(&second, "lsc build: tree cache codecs: parsed"),
            "{mode}: the codecs are the first's text: {err}"
        );
        let line = codec_walk_said(&second).unwrap_or_default();
        assert_eq!(line, "linked (key: source), kept by content", "{mode}: {err}");
        assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "{mode}: other bytes: {err}");
        let verified = store_build_of(&directory, "flip.lsc", "one", Some(&store), &verify);
        let err = text(&verified.stderr);
        assert!(verified.status.success(), "{mode}: under verify: {err}");
        assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{mode}: {err}");
        assert!(
            said(&verified, "lsc build: cache lookup skipped: LSC_CODEC_WALK_ACROSS=verify"),
            "{mode}: {err}"
        );
        assert_eq!(codec_walk_said(&verified).as_deref(), Some("compared (by content)"), "{mode}: {err}");
        assert!(
            std::fs::read(directory.join("out-one/out")).unwrap() == want,
            "{mode}: verify: other bytes: {err}"
        );
    }
}

/// c1a: two programs that each encode a `Point` of a module of its own,
/// `pa` and `pb`, with the same fields, take no walk of each other's, and
/// the second builds the bytes of a build without any store. With the
/// codecs named by count (`LSC_CODEC_NAMES=count`) the two programs'
/// codecs are the same text (the second takes the first's codecs tree,
/// `read, from another program`), which names the type only by the alias:
/// the walk kept by content is keyed by the type each alias names, which
/// tells them apart. Named by type, the default, each body's name holds a
/// hash of its type (json_codec.lsc, `CodecTypes.nameAll`), so the two
/// texts differ (`parsed`) and the key's `source` part refuses the first's
/// walk too. (Two real programs first suspected of this case turned out to
/// name the same types; this test builds the case itself.)
#[cfg(target_os = "linux")]
#[test]
fn the_same_codecs_text_with_aliases_of_other_types_takes_no_walk() {
    for (mode, names) in [("type", None), ("count", Some(("LSC_CODEC_NAMES", "count")))] {
        let directory = scratch(&format!("codec-walk-other-alias-types-{mode}"));
        let _holder = ClosureHolder::of(&directory);
        for module in ["pa", "pb"] {
            std::fs::create_dir_all(directory.join(module)).unwrap();
            std::fs::write(
                directory.join(format!("{module}/{module}.lsc")),
                "pub struct Point:\n  x: int\n  y: int = 2\n",
            )
            .unwrap();
            std::fs::write(
                directory.join(format!("twin_{module}.lsc")),
                format!(
                    "import lsc/json\nimport {module}\n\nfn main[log]():\n  p = json.encode<{module}.Point>({module}.Point(x: 1))\n  if p is str: log(p)\n"
                ),
            )
            .unwrap();
        }
        let env: Vec<(&str, &str)> = names.into_iter().collect();
        let plain = store_build_of(&directory, "twin_pb.lsc", "plain", None, &env);
        assert!(plain.status.success(), "{mode}: {}", text(&plain.stderr));
        let want = std::fs::read(directory.join("out-plain/out")).unwrap();
        let store = closure_store(&directory, "store", Some(this_owner()));
        let mut drawn = env.clone();
        drawn.push(DRAW_NONE);
        let first = store_build_of(&directory, "twin_pa.lsc", "one", Some(&store), &drawn);
        let err = text(&first.stderr);
        assert!(first.status.success(), "{mode}: {err}");
        let line = codec_walk_said(&first).unwrap_or_default();
        assert!(line.ends_with(", kept by content"), "{mode}: first: {line}: {err}");
        let second = store_build_of(&directory, "twin_pb.lsc", "one", Some(&store), &drawn);
        let err = text(&second.stderr);
        assert!(second.status.success(), "{mode}: {err}");
        let tree = if names.is_some() {
            "lsc build: tree cache codecs: read, from another program"
        } else {
            "lsc build: tree cache codecs: parsed"
        };
        assert!(said(&second, tree), "{mode}: the codecs' tree is not `{tree}`: {err}");
        let line = codec_walk_said(&second).unwrap_or_default();
        assert!(line.contains("by content"), "{mode}: the walk by content was not asked: {line}: {err}");
        assert!(
            line.starts_with("linked ("),
            "{mode}: the walk of an alias of another type was taken: {line}: {err}"
        );
        assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "{mode}: other bytes: {err}");
    }
}

/// c1a: the codecs' arena holds more than the types the aliases name: the
/// types of the fields of the program's structs too, each by its linked name,
/// and a root's own type has no prefix there. A root that declares `Reply`
/// and a struct with a field of it (`Held.reply`) puts a bare `Reply` in
/// the arena, though no codec request or alias names it. The walk reads the arena only
/// through the aliases, so that name is not in its key (codec_kept.lsc,
/// `codecWalkNames` takes the names of the types the aliases name, not the
/// whole arena): a second root that differs only elsewhere takes the first's
/// walk and builds the bytes of a build without any store. Were the arena's
/// bare names read, each root's text would be in the key's members and the
/// second would miss with `linked (key: members)`.
#[cfg(target_os = "linux")]
#[test]
fn a_root_type_of_a_bare_codec_name_no_alias_names_keeps_the_walk_across_programs() {
    let directory = scratch("codec-walk-root-bare-name");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("replies")).unwrap();
    std::fs::write(
        directory.join("replies/replies.lsc"),
        "import lsc/json\n\npub struct Reply:\n  ok: bool\n  n: int = 3\n\npub fn said() -> str:\n  r = json.encode<Reply>(Reply(ok: true))\n  if r is str: return r\n  \"failed\"\n",
    )
    .unwrap();
    let root = "import replies\n\nstruct Reply:\n  text: str\n\nstruct Held:\n  reply: Reply\n  n: int\n\nfn main[log]():\n  h = Held(reply: Reply(text: \"root\"), n: 1)\n  log(h.reply.text)\n  log(h.n)\n  log(replies.said())\n";
    std::fs::write(directory.join("one.lsc"), root).unwrap();
    std::fs::write(directory.join("two.lsc"), format!("{root}  log(\"two\")\n")).unwrap();
    let plain = store_build_of(&directory, "two.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "one.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    let line = codec_walk_said(&first).unwrap_or_default();
    assert!(line.ends_with(", kept by content"), "first: {line}: {err}");
    let second = store_build_of(&directory, "two.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(
        said(&second, "lsc build: tree cache codecs: read, from another program"),
        "the two programs' codecs are not the same text, so this tests nothing: {err}"
    );
    assert_eq!(codec_walk_said(&second).as_deref(), Some("kept (by content)"), "{err}");
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "other bytes: {err}");
}

/// c1a: a root's own struct that the codecs decode is read by the walk
/// beyond the codecs' text: its decoder ends in a call of the struct's
/// `fn new` with the fields passed by `new`'s parameters (modules.lsc,
/// `decodedByNew`), which sit in the root's share of G alone. Two roots
/// whose codecs are the same text but whose `Point`'s `new` takes its
/// parameters in another order have the root among the walk's members
/// (`codecWalkMembers`: a name of the codecs the root declares), so the
/// second's walk is refused by its key's `members` part (`linked (key:
/// members)`) and it builds the bytes of a build without any store.
#[cfg(target_os = "linux")]
#[test]
fn a_root_struct_whose_new_takes_other_parameters_takes_no_walk() {
    let directory = scratch("codec-walk-root-new");
    let _holder = ClosureHolder::of(&directory);
    let root = |params: &str| {
        format!(
            "import lsc/json\n\nstruct Point:\n  x: int\n  y: int\n\n  fn new({params}) -> Point:\n    Self(x: x, y: y)\n\nfn main[log]():\n  p = json.decode<Point>(\"{{\\\"x\\\": 1, \\\"y\\\": 2}}\")\n  if p is Point: log(f'${{p.x}} ${{p.y}}')\n"
        )
    };
    std::fs::write(directory.join("xy.lsc"), root("x: int, y: int")).unwrap();
    std::fs::write(directory.join("yx.lsc"), root("y: int, x: int")).unwrap();
    let plain = store_build_of(&directory, "yx.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "xy.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    let line = codec_walk_said(&first).unwrap_or_default();
    assert!(line.ends_with(", kept by content"), "first: {line}: {err}");
    let second = store_build_of(&directory, "yx.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(
        said(&second, "lsc build: tree cache codecs: read, from another program"),
        "the two programs' codecs are not the same text, so this tests nothing: {err}"
    );
    // The root's `new` differs only in the root's share of G, the root's
    // `members` row: the key part that refuses the first's walk.
    let line = codec_walk_said(&second).unwrap_or_default();
    assert_eq!(line, "linked (key: members), kept by content", "the walk of another root's `new`: {err}");
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "other bytes: {err}");
}

/// c1a: `LSC_CODEC_WALK_ACROSS` acts only with a closure store
/// (build_cache.lsc, `cacheModes`), so without one its `verify` leaves the
/// build's lookup and the kept executable as they are: a second build of
/// the program takes the first's executable and links nothing.
#[cfg(target_os = "linux")]
#[test]
fn the_codec_walk_verify_without_a_closure_store_keeps_the_build_cache() {
    let directory = scratch("codec-walk-verify-no-store");
    codec_walk_programs(&directory);
    let verify = [("LSC_CODEC_WALK_ACROSS", "verify")];
    for round in ["first", "second"] {
        let built = store_build_of(&directory, "main.lsc", "one", None, &verify);
        let err = text(&built.stderr);
        assert!(built.status.success(), "{round}: {err}");
        assert!(!err.contains("LSC_CODEC_WALK_ACROSS=verify"), "{round}: {err}");
        if round == "second" {
            assert!(codec_walk_said(&built).is_none(), "second: the program was linked again: {err}");
        }
    }
}

/// c1a's verify and sample (R7 and R10 of 144RTW, as for a closure link
/// entry): a walk taken by content that the sample draws (one key in 50,
/// or `LSC_TEST_CHECK_DRAW=lsc/json#codecs`) is walked again and compared,
/// and where the two are the same the build goes on with a plain build's
/// bytes. Where they differ (forced here by
/// `LSC_TEST_CHECK_VERIFY=codec-walk-differ`) the build fails with lsc's
/// own error, one `LSC_CLOSURE_MISMATCH` line and exit status 6, writes no
/// executable and trips the store.
#[cfg(target_os = "linux")]
#[test]
fn a_codecs_walk_taken_by_content_that_differs_exits_6_and_trips_the_store() {
    let directory = scratch("codec-walk-mismatch");
    let _holder = ClosureHolder::of(&directory);
    codec_walk_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[DRAW_NONE]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let drawn = store_build_of(
        &directory,
        "other.lsc",
        "one",
        Some(&store),
        &[("LSC_TEST_CHECK_DRAW", "lsc/json#codecs")],
    );
    let err = text(&drawn.stderr);
    assert!(drawn.status.success(), "{err}");
    assert_eq!(codec_walk_said(&drawn).as_deref(), Some("compared (by content)"), "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "drawn: other bytes: {err}");
    // The executable the drawn build kept in the store's `build` folder
    // would serve the next build of the program whole, with no link.
    let _ = std::fs::remove_dir_all(store.join("build"));
    // In the first's cache home, which holds the walk, to an output of
    // its own.
    let differs = {
        std::fs::create_dir_all(directory.join("out-differ")).unwrap();
        store_lsc(
            &directory,
            &["build", "other.lsc", "-o", "out-differ/out"],
            "one",
            Some(&store),
            &[DRAW_NONE, ("LSC_TEST_CHECK_VERIFY", "codec-walk-differ")],
        )
    };
    let err = text(&differs.stderr);
    assert_eq!(differs.status.code(), Some(6), "{err}");
    assert_eq!(
        err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=lsc/json#codecs run=")).count(),
        1,
        "{err}"
    );
    assert!(
        err.contains("error: lsc's closure store: the closure link entry of lsc/json#codecs differs"),
        "{err}"
    );
    assert!(!directory.join("out-differ/out").exists(), "an executable was written: {err}");
    assert!(store.join("closure-off").exists(), "no trip file: {err}");
}

/// c1a's kill switch: under `LSC_CODEC_WALK_ACROSS=off` the codecs' link
/// says today's lines (none `by content`), keeps no walk by content, and
/// builds a plain build's bytes; with it on, a later program in the same
/// cache home finds no walk the switched-off builds kept, walks, and keeps
/// its own by content.
#[cfg(target_os = "linux")]
#[test]
fn the_codec_walk_kill_switch_restores_the_link_by_program() {
    let directory = scratch("codec-walk-off");
    let _holder = ClosureHolder::of(&directory);
    codec_walk_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let off = [DRAW_NONE, ("LSC_CODEC_WALK_ACROSS", "off")];
    for name in ["main.lsc", "other.lsc"] {
        let built = store_build_of(&directory, name, "one", Some(&store), &off);
        let err = text(&built.stderr);
        assert!(built.status.success(), "{name}: {err}");
        let said = codec_walk_said(&built).unwrap_or_default();
        assert!(said.starts_with("linked (") || said == "kept", "{name}: {said}: {err}");
        assert!(!err.contains("by content"), "{name}: {err}");
    }
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "off: other bytes");
    let _ = std::fs::remove_dir_all(store.join("build"));
    let on = store_build_of(&directory, "other.lsc", "one", Some(&store), &[DRAW_NONE]);
    let err = text(&on.stderr);
    assert!(on.status.success(), "{err}");
    let said = codec_walk_said(&on).unwrap_or_default();
    assert!(said.starts_with("linked (") && said.ends_with(", kept by content"), "on: {said}: {err}");
    assert!(std::fs::read(directory.join("out-one/out")).unwrap() == want, "on: other bytes: {err}");
}

/// A module that calls flow-narrowed optional closures (`Held<T>` `:=` and
/// optional union `!= null`) remaps `ClosureCall|<ty>` cleanly when its kept
/// check job merges after an earlier module shifts type ids, and misses /
/// rebuilds with the new behavior when only the closure's body or its
/// callee's signature changes.
#[test]
fn a_narrowed_closure_call_check_cache_remaps_and_rebuilds_on_closure_edit() {
    let directory = scratch("narrowed-closure-call-check");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(
        directory.join("early/early.lsc"),
        "pub fn bump(n: int) -> int:\n  n.add(1, saturate)\n\npub fn spare() -> int:\n  1\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("late/late.lsc"),
        "import early\n\nstruct Held<T>:\n  value: T | null\n\npub fn run(x: int) -> str:\n  inc = n => early.bump(n).text()\n  held = Held(value: inc)\n  let a = \"\"\n  if cb := held.value: now a = cb(x)\n  opt = if x > 0: inc else: null\n  let b = \"\"\n  if opt != null: now b = opt(x)\n  a + \" \" + b\n\npub fn tag() -> str:\n  \"ok\"\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  log(f'${early.spare()} ${late.run(3)} ${late.tag()}')\n",
    )
    .unwrap();
    let run_out = |dir: &Path, way: &str| -> String {
        let out = output_of(&mut Command::new(dir.join(format!("out-{way}/out"))));
        assert!(out.status.success(), "{way} out failed: {}", text(&out.stderr));
        text(&out.stdout).trim().to_string()
    };

    // Cold build with jobs (also checks against `verify` and `off`).
    let cold = step_ways(&directory, "kept", "jobs", &[]);
    assert!(cold.on.status.success(), "cold: {}", text(&cold.on.stderr));
    assert_eq!(run_out(&directory, "kept"), "1 4 4 ok");

    // 1. Add a closure + interned types in `early`, shifting type ids before
    // `late`: `late`'s kept check job merges with remapped `ClosureCall|<ty>`.
    edit(
        &directory,
        "early/early.lsc",
        "pub fn spare() -> int:\n  1\n",
        "pub fn spare() -> int:\n  got = [1, 2].map(n => n.text())\n  got.length()\n",
    );
    let shifted = step_ways(&directory, "kept", "jobs", &[]);
    assert!(shifted.on.status.success(), "shifted: {}", text(&shifted.on.stderr));
    assert_eq!(shifted.misses, names(&["early"]), "shifted: {}", text(&shifted.on.stderr));
    assert!(shifted.hits.contains(&"late".to_string()), "shifted hits: {:?}", shifted.hits);
    assert!(
        text(&shifted.on.stderr).contains("lsc build: check hit late: its kept job merged"),
        "shifted did not merge late: {}",
        text(&shifted.on.stderr)
    );
    assert_eq!(run_out(&directory, "kept"), "2 4 4 ok");

    // 2. Edit only the narrowed closure's body in `late`: `late` must miss and rebuild.
    edit(
        &directory,
        "late/late.lsc",
        "  inc = n => early.bump(n).text()\n",
        "  inc = n => early.bump(n).add(10, saturate).text()\n",
    );
    let body_edit = step_ways(&directory, "kept", "jobs", &[]);
    assert!(body_edit.on.status.success(), "body edit: {}", text(&body_edit.on.stderr));
    assert!(body_edit.misses.contains(&"late".to_string()), "body edit misses: {:?}", body_edit.misses);
    assert_eq!(run_out(&directory, "kept"), "2 14 14 ok");

    // 3. Edit only `early.bump`'s parameter signature (int -> int | null)
    // without touching `late`: `late`'s check reads `early.bump` inside the
    // narrowed closure, so `late` must miss and rebuild with the new behavior.
    edit(
        &directory,
        "early/early.lsc",
        "pub fn bump(n: int) -> int:\n  n.add(1, saturate)\n",
        "pub fn bump(n: int | null) -> int:\n  (n ?: 0).add(2, saturate)\n",
    );
    let sig_edit = step_ways(&directory, "kept", "jobs", &[]);
    assert!(sig_edit.on.status.success(), "sig edit: {}", text(&sig_edit.on.stderr));
    assert!(sig_edit.misses.contains(&"early".to_string()), "sig edit misses: {:?}", sig_edit.misses);
    assert!(sig_edit.misses.contains(&"late".to_string()), "sig edit misses: {:?}", sig_edit.misses);
    assert_eq!(run_out(&directory, "kept"), "2 15 15 ok");
}

/// The check digest across line a build printed (`check digest across:
/// <mode>, ...`): its mode and its numbers, in order (`count, would hit H
/// of G, differ D`; `closure, reused R of G, compared C, differ D`), or
/// none where it printed none.
#[cfg(target_os = "linux")]
fn digest_across(output: &Output) -> Option<(String, Vec<usize>)> {
    let err = text(&output.stderr);
    let line = err.lines().find_map(|line| line.strip_prefix("lsc build: check digest across: "))?;
    let mode = line.split(',').next().unwrap_or("").to_string();
    let numbers: Vec<usize> = line
        .split(|c: char| !c.is_ascii_digit())
        .filter(|word| !word.is_empty())
        .map(|word| word.parse().unwrap())
        .collect();
    Some((mode, numbers))
}

/// Two programs over one library module m, at another index in each: the
/// second's root imports q first, so m's slot, its module index and every
/// id before it differ, and its root differs too. m's import closure (m
/// alone) is the same in both.
#[cfg(target_os = "linux")]
fn digest_across_programs(directory: &Path) {
    for dir in ["m", "q"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("m/m.lsc"),
        "pub struct Point:\n  x: int\n  y: int = 2\n\npub fn f() -> int:\n  Point(x: 1).y\n\npub fn s() -> int:\n  [2, 3].map(x => x.add(1, saturate)).length()\n",
    )
    .unwrap();
    std::fs::write(directory.join("q/q.lsc"), "pub fn q() -> int:\n  [7, 8, 9].length()\n").unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\n\nfn mine() -> int:\n  5\n\nfn main[log]():\n  log(m.f().add(m.s(), saturate).add(mine(), saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import q\nimport m\n\nfn theirs() -> str:\n  \"other\"\n\nfn more() -> int:\n  [1, 2, 3, 4].length()\n\nfn main[log]():\n  log(theirs())\n  log(q.q().add(m.s(), saturate).add(m.f(), saturate).add(more(), saturate).text())\n",
    )
    .unwrap();
}

/// The closure-store digest entries under `dir`.
#[cfg(target_os = "linux")]
fn digest_across_entries(dir: &Path) -> Vec<PathBuf> {
    entries_under(dir)
        .into_iter()
        .filter(|(_, version)| version == "lsc2-check-digest-across 1")
        .map(|(path, _)| path)
        .collect()
}

/// The closure-store digest entries under `dir` with their bytes and
/// their meta files' bytes, in order, so a test sees an entry rewritten in
/// place as well as one added or removed.
#[cfg(target_os = "linux")]
fn digest_across_contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>, Vec<u8>)> {
    let mut contents: Vec<(PathBuf, Vec<u8>, Vec<u8>)> = digest_across_entries(dir)
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap_or_default();
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            (path, bytes, meta)
        })
        .collect();
    contents.sort();
    contents
}

/// 3f-2a (the closure keys' Amendment 4): a group's slot parts are
/// shared across the programs of one run through the closure store
/// (`LSC_CHECK_DIGEST_ACROSS`, check_digest_reuse.lsc), keyed by its
/// module's closure link key and recorded reads, not by its index or the
/// program's `link_after`. m sits at another index under another root in
/// the second program, whose own cache home holds nothing: under `closure`
/// it takes m's parts from the first program's entry, and builds the bytes
/// a build without any store builds. Under `count` it takes nothing and
/// says how many it would have taken and that none differs from working
/// them out; under `verify` every taken group is worked out again and none
/// differs; and builds that find every group they key leave each entry's
/// bytes as they were. Unset, the mode is `off`: no line, and no digest
/// entry read or kept.
#[cfg(target_os = "linux")]
#[test]
fn a_module_at_another_index_under_another_root_shares_its_digests_through_the_closure_store() {
    let directory = scratch("digest-across-two-programs");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    assert!(digest_across(&plain).is_none(), "a build without a store: {}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let closure = [("LSC_CHECK_DIGEST_ACROSS", "closure")];
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &closure);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    let (mode, numbers) = digest_across(&first).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "closure", "{err}");
    assert_eq!(numbers[0], 0, "the first program took a digest across: {err}");
    assert!(
        !digest_across_entries(&store.join("check")).is_empty(),
        "the first program kept no digest entry in the store: {err}"
    );
    assert!(
        digest_across_entries(&directory.join("cache-one")).is_empty(),
        "a closure-store digest entry went to the cache home"
    );
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &closure);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(link_closure_hits(&second).iter().any(|h| h == "m"), "m's link was not shared: {err}");
    let (mode, numbers) = digest_across(&second).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "closure", "{err}");
    assert!(numbers[0] >= 1, "m's groups were not taken across programs: {err}");
    assert_eq!(numbers.last(), Some(&0), "a taken group differs: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    // The store now holds every group of other.lsc's with a key, so the
    // builds of it below find each and keep nothing more
    // (`checkDigestAcrossStore` keeps only groups worked out and not found):
    // each entry's bytes and meta stay as they are.
    let held = digest_across_contents(&store.join("check"));
    // `count`: nothing taken, the would-be hits compared. The store
    // already keeps other.lsc's executable (build_cache.lsc,
    // `closureBuildDir`), which a build of the same sources would take
    // whole; `LSC_CHECK_MERGE_DECODE=twice` leaves kept executables unused.
    let counted = store_build_of(
        &directory,
        "other.lsc",
        "three",
        Some(&store),
        &[("LSC_CHECK_DIGEST_ACROSS", "count"), ("LSC_CHECK_MERGE_DECODE", "twice")],
    );
    let err = text(&counted.stderr);
    assert!(counted.status.success(), "{err}");
    let (mode, numbers) = digest_across(&counted).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "count", "{err}");
    assert!(numbers[0] >= 1, "count would hit nothing: {err}");
    assert_eq!(numbers.last(), Some(&0), "a would-be hit differs: {err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "count: other bytes: {err}");
    // `verify`: every taken group worked out again, none differs.
    let verified = store_build_of(
        &directory,
        "other.lsc",
        "four",
        Some(&store),
        &[("LSC_CHECK_DIGEST_ACROSS", "closure"), ("LSC_CHECK_CACHE", "verify")],
    );
    let err = text(&verified.stderr);
    assert!(verified.status.success(), "under verify: {err}");
    let (_, numbers) = digest_across(&verified).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert!(numbers[0] >= 1, "verify took nothing: {err}");
    assert_eq!(numbers[2], numbers[0], "verify compared not every taken group: {err}");
    assert_eq!(numbers[3], 0, "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    assert!(
        digest_across_contents(&store.join("check")) == held,
        "a build that found each of its groups changed the store's digest entries"
    );
    // Unset, `off`: no line, no digest entry read or kept, the same bytes.
    let unset =
        store_build_of(&directory, "other.lsc", "five", Some(&store), &[("LSC_CHECK_MERGE_DECODE", "twice")]);
    let err = text(&unset.stderr);
    assert!(unset.status.success(), "unset: {err}");
    assert!(err.contains("check cache: "), "unset: no check: {err}");
    assert!(digest_across(&unset).is_none(), "unset: a digest across line: {err}");
    assert!(
        digest_across_contents(&store.join("check")) == held,
        "unset: the store's digest entries changed"
    );
    assert!(std::fs::read(directory.join("out-five/out")).unwrap() == want, "unset: other bytes: {err}");
}

/// The cache home's module facts entries under `dir` that hold a check
/// digest pack (check_digest_reuse.lsc, `checkDigestPackKind`).
#[cfg(target_os = "linux")]
fn digest_packs_at_home(dir: &Path) -> usize {
    entries_under(dir)
        .into_iter()
        .filter(|(_, version)| version == "lsc2-module-facts 1")
        .filter(|(path, _)| {
            let bytes = std::fs::read(path).unwrap_or_default();
            bytes.windows(17).any(|w| w == b"check-digest-pack")
        })
        .count()
}

/// The rule that keeps the store's parts out of the cache home
/// (check_cache.lsc, where a check that took a group across programs sets
/// `CheckCache.closure_tainted`): here no other closure hit sets it. The
/// store keeps only the first program's digest entries, its link and
/// check entries removed, so the second program links and checks m
/// itself, keeping both back in the store, and takes m's groups alone.
/// Its cache home keeps no digest pack, where the first program's, which
/// took nothing, keeps one; and it builds the bytes a build without any
/// store builds.
#[cfg(target_os = "linux")]
#[test]
fn a_check_that_takes_digests_across_with_no_other_closure_hit_keeps_no_digest_pack_at_home() {
    let directory = scratch("digest-across-taint");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let closure = [("LSC_CHECK_DIGEST_ACROSS", "closure")];
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &closure);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    assert!(
        digest_packs_at_home(&directory.join("cache-one")) > 0,
        "the first program kept no digest pack in its cache home: {err}"
    );
    let digests = digest_across_entries(&store);
    assert!(!digests.is_empty(), "the first program kept no digest entry in the store: {err}");
    let mut removed = 0;
    for (path, _) in entries_under(&store) {
        if !digests.contains(&path) {
            std::fs::remove_file(&path).unwrap();
            std::fs::remove_file(path.with_extension("meta")).unwrap();
            removed += 1;
        }
    }
    assert!(removed > 0, "the store held no link or check entry: {err}");
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &closure);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(link_closure_hits(&second).is_empty(), "a link was a closure hit: {err}");
    assert!(err.contains("lsc build: check closure: 0 hits"), "a check job was a closure hit: {err}");
    let (mode, numbers) = digest_across(&second).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "closure", "{err}");
    assert!(numbers[0] >= 1, "m's groups were not taken across programs: {err}");
    assert_eq!(numbers.last(), Some(&0), "a taken group differs: {err}");
    assert_eq!(
        digest_packs_at_home(&directory.join("cache-two")),
        0,
        "a check that took groups across programs kept a digest pack in its cache home: {err}"
    );
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
}

/// Must-miss 4 (found by the S1→S2 gate in `count`): a group whose slot
/// digest writes a place as the joined text has it, here a typed const's
/// colon (`L:C`, parser.lsc's `colon`), keys apart in a program where its
/// module starts at another line. k sits after a long q in the second
/// program, so its colon's line differs while its closure link key, which
/// counts lines from the module's own first, does not. With the key
/// without the group's places (check_digest_reuse.lsc,
/// `checkDigestAcrossPlaces`), the second program's compare found k's
/// group differ and failed the build (exit 6); with them, k's group misses,
/// m's (moved as far, with no such place) still hits, and nothing differs,
/// under `count` and under `closure` with `verify`.
#[cfg(target_os = "linux")]
#[test]
fn a_typed_const_in_a_module_at_another_line_keys_its_group_apart_across_programs() {
    let directory = scratch("digest-across-typed-const");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    std::fs::create_dir_all(directory.join("k")).unwrap();
    std::fs::write(
        directory.join("k/k.lsc"),
        "pub const limit: int = 3\n\npub fn k() -> int:\n  limit.add(1, saturate)\n",
    )
    .unwrap();
    let pad = "// a line before q's code\n".repeat(2100);
    std::fs::write(directory.join("q/q.lsc"), format!("{pad}pub fn q() -> int:\n  [7, 8, 9].length()\n"))
        .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import m\nimport k\n\nfn main[log]():\n  log(m.f().add(k.k(), saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import q\nimport m\nimport k\n\nfn main[log]():\n  log(q.q().add(m.s(), saturate).add(k.k(), saturate).text())\n",
    )
    .unwrap();
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let count = [("LSC_CHECK_DIGEST_ACROSS", "count")];
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &count);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &count);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    let (mode, numbers) = digest_across(&second).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "count", "{err}");
    assert!(numbers[0] >= 1, "m's groups would hit nothing: {err}");
    assert_eq!(numbers.last(), Some(&0), "a would-be hit differs: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "count: other bytes: {err}");
    // `closure` under `verify`: every taken group worked out again. The
    // store keeps other.lsc's executable from the build before, which
    // `LSC_CHECK_MERGE_DECODE=twice` leaves unused.
    let verified = store_build_of(
        &directory,
        "other.lsc",
        "three",
        Some(&store),
        &[
            ("LSC_CHECK_DIGEST_ACROSS", "closure"),
            ("LSC_CHECK_CACHE", "verify"),
            ("LSC_CHECK_MERGE_DECODE", "twice"),
        ],
    );
    let err = text(&verified.stderr);
    assert!(verified.status.success(), "under verify: {err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    let (_, numbers) = digest_across(&verified).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert!(numbers[0] >= 1, "verify took nothing: {err}");
    assert_eq!(numbers[3], 0, "{err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "verify: other bytes: {err}");
}

/// Under `LSC_CODEC_PER_MODULE=off` a module's codec entries are named
/// across the program, so its link has no closure key and its groups no
/// key across programs: the second program takes none of the first's
/// digest entries and says nothing of them, and builds the bytes of a
/// build with it off and without any store.
#[cfg(target_os = "linux")]
#[test]
fn with_codecs_named_across_the_program_no_digest_goes_through_the_closure_store() {
    let directory = scratch("digest-across-codecs-off");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    let off = [("LSC_CODEC_PER_MODULE", "off"), ("LSC_CHECK_DIGEST_ACROSS", "closure")];
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &off);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(
        &directory,
        "main.lsc",
        "one",
        Some(&store),
        &[("LSC_CHECK_DIGEST_ACROSS", "closure")],
    );
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &off);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    if let Some((_, numbers)) = digest_across(&second) {
        assert_eq!(numbers[0], 0, "a group was taken across programs: {err}");
    }
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
}

/// Tag 16 (check_cache.lsc's `madeNamePlace`), the one writer found that
/// puts an accessor whose line is not its slot's module's in a slot: m's
/// `Box` takes k's `Style()` as a field's default, whose `tier` defaults
/// to k's `.high`, and the checker's completion of `Box()` copies that
/// accessor, at m's line, into the root's slot (`moduleLineOf fell back
/// for 1 of 4 accessor nodes`), where `madeNamePlace` keeps the joined
/// text's line, which differs between these two programs. The root has no
/// key across programs, so nothing differs today; were such a copy in a
/// keyed module's slot, the places part keys its line
/// (check_digest_reuse.lsc, `checkDigestAcrossPlaces`, key version 3; the
/// unit case `keys each accessor's line as the slot digest writes it`).
/// Under `count` and under `closure` with `verify`, nothing differs and
/// the bytes are a plain build's.
#[cfg(target_os = "linux")]
#[test]
fn an_accessor_copied_from_another_modules_default_differs_nowhere_across_programs() {
    let directory = scratch("digest-across-copied-accessor");
    let _holder = ClosureHolder::of(&directory);
    for dir in ["k", "m", "q"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("k/k.lsc"),
        "pub type Tier = .low | .high\n\npub struct Style:\n  tier: Tier = .high\n  n: int = 1\n\npub fn shown(s: Style) -> str:\n  f'${s.tier} ${s.n}'\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        "import k\n\npub struct Box:\n  style: k.Style = k.Style()\n  w: int = 2\n\npub fn made() -> str:\n  b = Box()\n  k.shown(b.style)\n",
    )
    .unwrap();
    let pad = "// a line before q's code\n".repeat(2100);
    std::fs::write(directory.join("q/q.lsc"), format!("{pad}pub fn q() -> int:\n  [7, 8, 9].length()\n"))
        .unwrap();
    std::fs::write(directory.join("main.lsc"), "import k\nimport m\n\nfn main[log]():\n  log(m.made())\n")
        .unwrap();
    std::fs::write(
        directory.join("other.lsc"),
        "import q\nimport k\nimport m\n\nfn main[log]():\n  log(q.q().text())\n  log(m.made())\n",
    )
    .unwrap();
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let store = closure_store(&directory, "store", Some(this_owner()));
    let count = [("LSC_CHECK_DIGEST_ACROSS", "count")];
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &count);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let second = store_build_of(&directory, "other.lsc", "two", Some(&store), &count);
    let err = text(&second.stderr);
    assert!(second.status.success(), "{err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    let (mode, numbers) = digest_across(&second).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(mode, "count", "{err}");
    assert_eq!(numbers.last(), Some(&0), "a would-be hit differs: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "count: other bytes: {err}");
    // `closure` under `verify`: every taken group worked out again. The
    // store keeps other.lsc's executable from the build before, which
    // `LSC_CHECK_MERGE_DECODE=twice` leaves unused.
    let verified = store_build_of(
        &directory,
        "other.lsc",
        "three",
        Some(&store),
        &[
            ("LSC_CHECK_DIGEST_ACROSS", "closure"),
            ("LSC_CHECK_CACHE", "verify"),
            ("LSC_CHECK_MERGE_DECODE", "twice"),
        ],
    );
    let err = text(&verified.stderr);
    assert!(verified.status.success(), "under verify: {err}");
    assert!(!err.contains("LSC_CLOSURE_MISMATCH"), "{err}");
    let (_, numbers) = digest_across(&verified).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert_eq!(numbers[3], 0, "{err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "verify: other bytes: {err}");
}

/// A digest entry of the closure store that differs from working its
/// group out again (its parts read back as zeros here, by
/// `LSC_TEST_CHECK_VERIFY=digest-across-tamper`) fails the build as a
/// closure hit that differs does (R7): one `LSC_CLOSURE_MISMATCH` line
/// with `kind=digest`, lsc's own error, exit status 6, the store's trip
/// file, no binary, and one line in the record of digest differences
/// (`LSC_CHECK_DIGEST_RECORD`) with `mode=closure`. Each way `closure`
/// finds it: the sample (`LSC_TEST_CHECK_DRAW=m` draws m's groups) and
/// `verify`. Under `count`,
/// which takes nothing, the build goes on
/// (`a_count_mode_digest_difference_keeps_the_build_and_its_record_refuses_closure`).
#[cfg(target_os = "linux")]
#[test]
fn a_digest_entry_that_differs_from_working_it_out_again_exits_6_and_trips_the_store() {
    let ways: [(&str, Vec<(&str, &str)>); 2] = [
        ("sample", vec![("LSC_CHECK_DIGEST_ACROSS", "closure"), ("LSC_TEST_CHECK_DRAW", "m")]),
        ("verify", vec![("LSC_CHECK_DIGEST_ACROSS", "closure"), ("LSC_CHECK_CACHE", "verify")]),
    ];
    for (way, env) in ways {
        let directory = scratch(&format!("digest-across-tamper-{way}"));
        let _holder = ClosureHolder::of(&directory);
        digest_across_programs(&directory);
        let store = closure_store(&directory, "store", Some(this_owner()));
        let first = store_build_of(
            &directory,
            "main.lsc",
            "one",
            Some(&store),
            &[("LSC_CHECK_DIGEST_ACROSS", "count")],
        );
        assert!(first.status.success(), "{way}: {}", text(&first.stderr));
        let home = directory.join("home");
        let state = directory.join("state");
        let record = directory.join("record.log");
        let record_path = record.to_str().unwrap().to_string();
        let mut tampered = env.clone();
        tampered.push(("LSC_TEST_CHECK_VERIFY", "digest-across-tamper"));
        tampered.push(("LSC_CHECK_DIGEST_RECORD", record_path.as_str()));
        tampered.push(("HOME", home.to_str().unwrap()));
        tampered.push(("XDG_STATE_HOME", state.to_str().unwrap()));
        let differs = store_build_of(&directory, "other.lsc", "two", Some(&store), &tampered);
        let err = text(&differs.stderr);
        assert_eq!(differs.status.code(), Some(6), "{way}: {err}");
        let lines: Vec<&str> =
            err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=m run=")).collect();
        assert_eq!(lines.len(), 1, "{way}: {err}");
        assert!(lines[0].ends_with(" kind=digest"), "{way}: {err}");
        assert!(
            err.contains("error: lsc's closure store: the closure job of m group ")
                && err.contains("content digest"),
            "{way}: {err}"
        );
        assert!(store.join("closure-off").exists(), "{way}: no trip file: {err}");
        assert!(!directory.join("out-two/out").exists(), "{way}: a binary: {err}");
        let kept = std::fs::read_to_string(&record).unwrap_or_default();
        let kept_lines: Vec<&str> = kept.lines().collect();
        assert_eq!(kept_lines.len(), 1, "{way}: record: {kept:?}");
        assert!(
            kept_lines[0].starts_with("v1 key=3 at=")
                && kept_lines[0].contains(" mode=closure lsc=")
                && kept_lines[0].contains(" module=m group="),
            "{way}: record: {kept:?}"
        );
        let logged = timings_logs_under(&[&home, &state]);
        assert!(logged.is_empty(), "{way}: the mismatch logged timings: {logged:?}");
    }
}

/// 3f-2a-r: under `count` (set by env; unset is `off`), a digest entry
/// that differs from working its group out again (read back as zeros by
/// `LSC_TEST_CHECK_VERIFY=digest-across-tamper`) was taken by nothing, so
/// the build keeps its own verdict and binary, the bytes of a build
/// without any store. It still says so loudly: one `LSC_CLOSURE_MISMATCH`
/// line ending `kind=digest mode=count (nothing reused)`, a warning, the
/// store's trip file, and one `key=3` line in the record of digest
/// differences (`LSC_CHECK_DIGEST_RECORD`, check_digest_reuse.lsc,
/// `checkDigestRecordPath`). While that record holds it, `closure` is
/// refused, in a store of its own too, and the check compares as `count`;
/// a record of an older key's version alone refuses nothing, and a record
/// that is not a readable file refuses.
#[cfg(target_os = "linux")]
#[test]
fn a_count_mode_digest_difference_keeps_the_build_and_its_record_refuses_closure() {
    let directory = scratch("digest-across-count-differs");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let record = directory.join("record.log");
    let record_path = record.to_str().unwrap().to_string();
    let recorded = ("LSC_CHECK_DIGEST_RECORD", record_path.as_str());
    let store = closure_store(&directory, "store", Some(this_owner()));
    let count = ("LSC_CHECK_DIGEST_ACROSS", "count");
    let first = store_build_of(&directory, "main.lsc", "one", Some(&store), &[recorded, count]);
    let err = text(&first.stderr);
    assert!(first.status.success(), "{err}");
    assert_eq!(digest_across(&first).map(|(mode, _)| mode), Some("count".to_string()), "{err}");
    assert!(!record.exists(), "a build with no difference kept a record: {err}");
    let differs = store_build_of(
        &directory,
        "other.lsc",
        "two",
        Some(&store),
        &[recorded, count, ("LSC_TEST_CHECK_VERIFY", "digest-across-tamper")],
    );
    let err = text(&differs.stderr);
    assert!(differs.status.success(), "count failed the build: {err}");
    let lines: Vec<&str> =
        err.lines().filter(|l| l.starts_with("LSC_CLOSURE_MISMATCH module=m run=")).collect();
    assert_eq!(lines.len(), 1, "{err}");
    assert!(lines[0].ends_with(" kind=digest mode=count (nothing reused)"), "{err}");
    assert!(
        err.contains("lsc build: warning: lsc's closure store: m group ")
            && err.contains("LSC_CHECK_DIGEST_ACROSS=count took nothing"),
        "{err}"
    );
    assert!(!err.contains("error: lsc's closure store"), "{err}");
    assert!(store.join("closure-off").exists(), "no trip file: {err}");
    assert!(std::fs::read(directory.join("out-two/out")).unwrap() == want, "other bytes: {err}");
    let kept = std::fs::read_to_string(&record).unwrap_or_default();
    let kept_lines: Vec<&str> = kept.lines().collect();
    assert_eq!(kept_lines.len(), 1, "record: {kept:?}");
    assert!(
        kept_lines[0].starts_with("v1 key=3 at=")
            && kept_lines[0].contains(" mode=count lsc=")
            && kept_lines[0].contains(" module=m group="),
        "record: {kept:?}"
    );
    // `closure` in a fresh store, while the record holds a difference:
    // refused, compared as `count`, the same bytes.
    let fresh = closure_store(&directory, "fresh", Some(this_owner()));
    let closure = ("LSC_CHECK_DIGEST_ACROSS", "closure");
    let refused = store_build_of(&directory, "other.lsc", "three", Some(&fresh), &[recorded, closure]);
    let err = text(&refused.stderr);
    assert!(refused.status.success(), "{err}");
    assert!(
        err.contains("lsc build: LSC_CHECK_DIGEST_ACROSS=closure refused, checked as count: ")
            && err.contains("records 1 digest difference(s) under key version 3"),
        "{err}"
    );
    assert_eq!(digest_across(&refused).map(|(mode, _)| mode), Some("count".to_string()), "{err}");
    assert!(std::fs::read(directory.join("out-three/out")).unwrap() == want, "refused: other bytes: {err}");
    // A record of key version 2's differences alone refuses nothing.
    let older = directory.join("older.log");
    std::fs::write(&older, "v1 key=2 at=1 mode=count lsc=0123456789abcdef module=m group=0 store=/s\n")
        .unwrap();
    let older_path = older.to_str().unwrap().to_string();
    let other = closure_store(&directory, "other", Some(this_owner()));
    let taken = store_build_of(
        &directory,
        "main.lsc",
        "four",
        Some(&other),
        &[("LSC_CHECK_DIGEST_RECORD", older_path.as_str()), closure],
    );
    let err = text(&taken.stderr);
    assert!(taken.status.success(), "{err}");
    assert!(!err.contains("refused, checked as count"), "an older key's record refused closure: {err}");
    assert_eq!(digest_across(&taken).map(|(mode, _)| mode), Some("closure".to_string()), "{err}");
    // A folder where the record should be: refused, never read as empty.
    let folder = directory.join("record-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let folder_path = folder.to_str().unwrap().to_string();
    let last = closure_store(&directory, "last", Some(this_owner()));
    let unreadable = store_build_of(
        &directory,
        "main.lsc",
        "five",
        Some(&last),
        &[("LSC_CHECK_DIGEST_RECORD", folder_path.as_str()), closure],
    );
    let err = text(&unreadable.stderr);
    assert!(unreadable.status.success(), "{err}");
    assert!(err.contains("LSC_CHECK_DIGEST_ACROSS=closure refused, checked as count: "), "{err}");
    assert_eq!(digest_across(&unreadable).map(|(mode, _)| mode), Some("count".to_string()), "{err}");
}

/// The kill switches of the digests across programs: its own
/// (`LSC_CHECK_DIGEST_ACROSS=off`), the digest reuse's
/// (`LSC_CHECK_DIGEST_REUSE=off`), and the closure store's
/// (`LSC_CHECK_ACROSS=off`, the host's kill file through
/// `LSC_TEST_CLOSURE_HOST_OFF`). Each takes no digest across programs,
/// says no `check digest across` line, leaves the store's digest entries
/// as they were, each byte of each entry and its meta file, and builds the
/// bytes of a build without any store; with none of them set, the same
/// build takes and keeps entries.
#[cfg(target_os = "linux")]
#[test]
fn the_kill_switches_turn_the_digests_across_programs_off() {
    let directory = scratch("digest-across-kill");
    let _holder = ClosureHolder::of(&directory);
    digest_across_programs(&directory);
    let store = closure_store(&directory, "store", Some(this_owner()));
    let first = store_build_of(
        &directory,
        "main.lsc",
        "one",
        Some(&store),
        &[("LSC_CHECK_DIGEST_ACROSS", "closure")],
    );
    assert!(first.status.success(), "{}", text(&first.stderr));
    let kept = digest_across_contents(&store.join("check"));
    assert!(!kept.is_empty(), "the first program kept no digest entry: {}", text(&first.stderr));
    let plain = store_build_of(&directory, "other.lsc", "plain", None, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want = std::fs::read(directory.join("out-plain/out")).unwrap();
    let off_file = directory.join("host.off");
    std::fs::write(&off_file, "").unwrap();
    let off_path = off_file.to_str().unwrap().to_string();
    let cases: Vec<(&str, (&str, &str))> = vec![
        ("LSC_CHECK_DIGEST_ACROSS=off", ("LSC_CHECK_DIGEST_ACROSS", "off")),
        ("LSC_CHECK_DIGEST_REUSE=off", ("LSC_CHECK_DIGEST_REUSE", "off")),
        ("LSC_CHECK_ACROSS=off", ("LSC_CHECK_ACROSS", "off")),
        ("the kill file", ("LSC_TEST_CLOSURE_HOST_OFF", &off_path)),
    ];
    // Each build of other.lsc checks: none takes the executable an earlier
    // one kept in the store (`LSC_CHECK_MERGE_DECODE=twice` leaves kept
    // executables unused, build_cache.lsc).
    let twice = ("LSC_CHECK_MERGE_DECODE", "twice");
    let mut failed: Vec<String> = Vec::new();
    for (i, (what, setting)) in cases.iter().enumerate() {
        let cache = format!("killed-{i}");
        let built = store_build_of(
            &directory,
            "other.lsc",
            &cache,
            Some(&store),
            &[("LSC_CHECK_DIGEST_ACROSS", "closure"), twice, *setting],
        );
        if !built.status.success() {
            failed.push(format!("{what}: failed: {}", text(&built.stderr)));
        } else if !text(&built.stderr).contains("check cache: ") {
            failed.push(format!("{what}: no check: {}", text(&built.stderr)));
        } else if let Some(line) = digest_across(&built) {
            failed.push(format!("{what}: a digest across line: {line:?}"));
        } else if digest_across_contents(&store.join("check")) != kept {
            failed.push(format!("{what}: the store's digest entries or their contents changed"));
        } else if std::fs::read(directory.join(format!("out-{cache}/out"))).unwrap() != want {
            failed.push(format!("{what}: other bytes"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    let on = store_build_of(
        &directory,
        "other.lsc",
        "on",
        Some(&store),
        &[("LSC_CHECK_DIGEST_ACROSS", "closure"), twice],
    );
    let err = text(&on.stderr);
    assert!(on.status.success(), "{err}");
    let (_, numbers) = digest_across(&on).unwrap_or_else(|| panic!("no digest across line: {err}"));
    assert!(numbers[0] >= 1, "with no switch off, nothing was taken: {err}");
    assert!(
        digest_across_contents(&store.join("check")).len() > kept.len(),
        "with no switch off, q's groups were not kept: {err}"
    );
}

/// Cross-program closure store with reversed module import order: a shared
/// module cut into file groups (`a_rest.lsc` holding a variadic call
/// `...parts: List<Bytes>`, `b_defaults.lsc` expanding defaults in both its
/// slot and a linker-appended parameter-default section) must not have its
/// rest-list node ids misrelocated into an `expandSpreads` section when built
/// after another program that imports the sibling module in the opposite order.
#[cfg(target_os = "linux")]
#[test]
fn a_closure_store_relocates_rest_lists_across_reversed_module_order() {
    let directory = scratch("closure-rest-order");
    let _holder = ClosureHolder::of(&directory);
    std::fs::create_dir_all(directory.join("shared")).unwrap();
    std::fs::create_dir_all(directory.join("other")).unwrap();
    std::fs::create_dir_all(directory.join("tail")).unwrap();
    std::fs::write(
        directory.join("shared/a_rest.lsc"),
        "fn joinBytes(...parts: List<Bytes>) -> int:\n\
         \x20 let n = 0\n\
         \x20 for p in parts:\n\
         \x20   now n = n.add(p.length(), saturate)\n\
         \x20 n\n\n\
         pub fn useRest() -> int:\n\
         \x20 raw = \"companys-rest-list-check\".bytes()\n\
         \x20 joinBytes(raw)\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("shared/b_defaults.lsc"),
        "pub struct Opt:\n\
         \x20 a: int = 1\n\
         \x20 b: int = 2\n\n\
         fn withOpt(o: Opt = Opt(a: 3)) -> int:\n\
         \x20 local = Opt(b: 4)\n\
         \x20 o.a.add(o.b, saturate).add(local.a, saturate).add(local.b, saturate)\n\n\
         pub fn useDefaults() -> int:\n\
         \x20 withOpt()\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("other/other.lsc"),
        "import shared\n\n\
         pub struct Pair:\n\
         \x20 x: int = 10\n\
         \x20 y: int = 20\n\n\
         pub fn bump(p: Pair) -> int:\n\
         \x20 full = shared.Opt(a: 7, b: 8)\n\
         \x20 q = Pair(...p, x: full.a)\n\
         \x20 q.x.add(q.y, saturate)\n",
    )
    .unwrap();
    std::fs::write(directory.join("tail/tail.lsc"), "pub fn zero() -> int:\n  0\n").unwrap();
    std::fs::write(
        directory.join("prog_a.lsc"),
        "import other\nimport shared\nimport tail\n\nfn main[log]():\n  log(shared.useDefaults().add(shared.useRest(), saturate).add(other.bump(other.Pair(x: 1, y: 2)), saturate).add(tail.zero(), saturate).text())\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("prog_b.lsc"),
        "import shared\nimport other\nimport tail\n\nfn main[log]():\n  log(shared.useDefaults().add(shared.useRest(), saturate).add(other.bump(other.Pair(x: 1, y: 2)), saturate).add(tail.zero(), saturate).text())\n",
    )
    .unwrap();
    let floor = ("LSC_TEST_CHECK_GROUP_FLOOR", "1");

    // Clean baseline of prog_b with no closure store.
    let plain = store_build_of(&directory, "prog_b.lsc", "plain", None, &[floor]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let want_bin = std::fs::read(directory.join("out-plain/out")).unwrap();

    // Populate closure store from prog_a (imports other before shared).
    let store = closure_store(&directory, "store", Some(this_owner()));
    let built_a = store_build_of(&directory, "prog_a.lsc", "cache-a", Some(&store), &[floor]);
    assert!(built_a.status.success(), "{}", text(&built_a.stderr));

    // Build prog_b (imports shared before other) using the closure store in
    // normal mode: must hit shared group 0's closure job, produce identical
    // bytes, and print 43 instead of dereferencing raw Bytes as List<Bytes>.
    let built_b = store_build_of(&directory, "prog_b.lsc", "cache-b", Some(&store), &[floor]);
    let err_b = text(&built_b.stderr);
    assert!(built_b.status.success(), "prog_b failed:\n{err_b}");
    assert!(
        said(&built_b, "lsc build: check hit shared group 0: its closure job merged"),
        "prog_b did not hit shared group 0 in closure store:\n{err_b}"
    );
    let got_bin = std::fs::read(directory.join("out-cache-b/out")).unwrap();
    assert_eq!(got_bin, want_bin, "prog_b binary differed from clean build:\n{err_b}");

    let ran = output_of(&mut Command::new(directory.join("out-cache-b/out")));
    assert!(ran.status.success(), "prog_b crashed: {}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout).trim(), "43");

    // Also confirm LSC_CHECK_CACHE=verify passes on the closure hit.
    let built_v = store_build_of(
        &directory,
        "prog_b.lsc",
        "cache-b-verify",
        Some(&store),
        &[floor, ("LSC_CHECK_CACHE", "verify")],
    );
    let err_v = text(&built_v.stderr);
    assert!(built_v.status.success(), "prog_b failed under verify:\n{err_v}");
    assert!(
        said(&built_v, "lsc build: check hit shared group 0: its closure job merged"),
        "prog_b under verify did not hit shared group 0 in closure store:\n{err_v}"
    );
    let got_v = std::fs::read(directory.join("out-cache-b-verify/out")).unwrap();
    assert_eq!(got_v, want_bin, "prog_b verify binary differed from clean build:\n{err_v}");
}

/// Per-module `expandSpreads` reuse (`LSC_SPREAD_REUSE`, spread_reuse.lsc):
/// keeps untouched modules' spread expansions across body edits and line/slot
/// shifts, invalidates every module when a cross-module struct field default,
/// field type, or type alias changes, matches `LSC_SPREAD_REUSE=off` byte for
/// byte, verifies cleanly under `LSC_SPREAD_REUSE=verify`, and drops tampered
/// entries under `LSC_TEST_CHECK_VERIFY=spread-tamper`.
#[test]
fn spread_reuse_hits_relocates_invalidates_and_verifies() {
    let directory = scratch("spread-reuse");
    let cache = directory.join("cache");
    std::fs::create_dir_all(directory.join("defs")).unwrap();
    std::fs::create_dir_all(directory.join("user")).unwrap();
    let defs_v1 = "pub struct Item:\n  a: int = 10\n  b: int = 20\n\npub type Alias = Item\n\npub fn makeItem() -> Item:\n  Item(a: 1)\n";
    let user_src = "import defs\n\npub fn run() -> int:\n  base = defs.makeItem()\n  p = defs.Item(...base, b: 3)\n  h = defs.Alias(...defs.makeItem(), a: 5)\n  d = defs.Item()\n  p.a.add(p.b, saturate).add(h.a, saturate).add(h.b, saturate).add(d.a, saturate).add(d.b, saturate)\n";
    let main_src = "import user\n\nfn main[log]():\n  log(user.run().text())\n";
    std::fs::write(directory.join("defs/defs.lsc"), defs_v1).unwrap();
    std::fs::write(directory.join("user/user.lsc"), user_src).unwrap();
    std::fs::write(directory.join("main.lsc"), main_src).unwrap();

    // Cold build under default LSC_SPREAD_REUSE=on (stores spread packs).
    let cold = mk_build(&directory, &cache, &[("LSC_SPREAD_REUSE", "on")]);
    assert!(cold.status.success(), "cold failed:\n{}", text(&cold.stderr));
    assert!(
        text(&cold.stderr).contains("spread reuse: kept 0 of "),
        "expected cold spread reuse log:\n{}",
        text(&cold.stderr)
    );
    let cold_off = mk_build(&directory, &directory.join("cache-off-1"), &[("LSC_SPREAD_REUSE", "off")]);
    assert!(cold_off.status.success(), "cold off failed:\n{}", text(&cold_off.stderr));

    // Warm body edit in defs (adds lines too, shifting user's line numbers & slot).
    let defs_v2 = defs_v1.replace("Item(a: 1)", "x = 2\n  y = 0\n  _ = y\n  Item(a: x)");
    std::fs::write(directory.join("defs/defs.lsc"), &defs_v2).unwrap();
    let warm = mk_build(&directory, &cache, &[("LSC_SPREAD_REUSE", "on")]);
    assert!(warm.status.success(), "warm failed:\n{}", text(&warm.stderr));
    let warm_err = text(&warm.stderr);
    assert!(
        warm_err.contains("spread reuse: kept 2 of 3 modules"),
        "expected 2 kept modules on warm body edit:\n{warm_err}"
    );
    let warm_bin = std::fs::read(directory.join("out-mk/out")).unwrap();

    // Verify mode on the same warm state must pass with zero differences.
    let verified = mk_build(&directory, &cache, &[("LSC_SPREAD_REUSE", "verify")]);
    assert!(verified.status.success(), "verify failed:\n{}", text(&verified.stderr));

    // Compare bit-exact against LSC_SPREAD_REUSE=off.
    let warm_off = mk_build(&directory, &directory.join("cache-off-2"), &[("LSC_SPREAD_REUSE", "off")]);
    assert!(warm_off.status.success(), "warm off failed:\n{}", text(&warm_off.stderr));
    let warm_off_bin = std::fs::read(directory.join("out-mk/out")).unwrap();
    assert_eq!(warm_bin, warm_off_bin, "LSC_SPREAD_REUSE=on binary differed from off");

    // Cross-module struct default edit in defs must invalidate all modules' spread packs.
    let defs_v3 = defs_v2.replace("b: int = 20", "b: int = 25");
    std::fs::write(directory.join("defs/defs.lsc"), &defs_v3).unwrap();
    let inv = mk_build(&directory, &cache, &[("LSC_SPREAD_REUSE", "on")]);
    assert!(inv.status.success(), "invalidated build failed:\n{}", text(&inv.stderr));
    assert!(
        text(&inv.stderr).contains("spread reuse: kept 0 of 3 modules"),
        "struct default edit did not invalidate spread packs:\n{}",
        text(&inv.stderr)
    );
    let inv_bin = std::fs::read(directory.join("out-mk/out")).unwrap();
    let inv_off = mk_build(&directory, &directory.join("cache-off-3"), &[("LSC_SPREAD_REUSE", "off")]);
    assert!(inv_off.status.success(), "inv off failed:\n{}", text(&inv_off.stderr));
    assert_eq!(inv_bin, std::fs::read(directory.join("out-mk/out")).unwrap());

    // Tamper hook under LSC_SPREAD_REUSE=verify must fail loudly and drop the bad pack.
    let defs_v4 = defs_v3.replace("x = 2", "x = 3");
    std::fs::write(directory.join("defs/defs.lsc"), &defs_v4).unwrap();
    let tampered = mk_build(
        &directory,
        &cache,
        &[("LSC_SPREAD_REUSE", "verify"), ("LSC_TEST_CHECK_VERIFY", "spread-tamper")],
    );
    assert!(!tampered.status.success(), "tampered verify unexpectedly succeeded");
    assert!(
        text(&tampered.stderr).contains("LSC_SPREAD_REUSE=verify"),
        "missing verify diagnostic on tamper:\n{}",
        text(&tampered.stderr)
    );
    // Clean rebuild after tamper drop succeeds, re-expands every module afresh
    // (proving the tampered pack was actually dropped), and matches off.
    let after_drop = mk_build(&directory, &cache, &[("LSC_SPREAD_REUSE", "verify")]);
    assert!(after_drop.status.success(), "post-drop rebuild failed:\n{}", text(&after_drop.stderr));
    assert!(
        text(&after_drop.stderr).contains("spread reuse: kept 0 of 3 modules"),
        "post-drop rebuild did not expand from empty pack:\n{}",
        text(&after_drop.stderr)
    );
}

/// Regression tests for `checkStopsKept` passing `codec_from, codec_to`
/// (`compiler/lsc/check_stops.lsc:702`) and `checkModuleEnds` passing `m.place`
/// (`compiler/lsc/check_module_keys.lsc:661, 690`) under `LSC_CHECK_RELOCATE=on`
/// and `LSC_MODULE_KEYS=verify`:
/// - When `a` outgrows its slot and shifts the codec section (`moved > from`),
///   both keys hit the relocated codec unit end facts: `0 lost reuse` and every
///   kept unit (including the codec unit) is decoded and counted in
///   `both_compared`. Without `codec_from, codec_to` at `check_stops.lsc:702`,
///   the codec unit's module end key misses (`1 lost reuse`, `both_compared`
///   short by 1); without `m.place` at `check_module_keys.lsc:661`,
///   `checkStopsRead` returns null and `both_compared` is short by 1.
/// - When a free function in `a` starts waiting, today's D moves and every
///   other unit — including the codec unit — hits only its module end key.
///   Every `end` + `uses` new-key-only hit must be decoded and compared
///   (`compared == end_new + uses_new`). Without `m.place` at
///   `check_module_keys.lsc:690` (or `codec_from, codec_to`), `checkStopsRead`
///   returns null for the codec unit and `compared` is short by 1.
#[test]
fn codec_module_ends_verify_compares_relocated_codec_unit() {
    let directory = scratch("codec-module-ends-verify");
    let cache = directory.join("cache");
    codec_program(&directory);
    edit(&directory, "a/a.lsc", "pub fn small", "fn quiet() -> int:\n  0\n\npub fn small");
    let verify_vars = [("LSC_MODULE_KEYS", "verify"), ("LSC_MODULE_KEYS_SAMPLE", "all")];

    let cold = mk_build(&directory, &cache, &verify_vars);
    assert!(cold.status.success(), "cold failed:\n{}", text(&cold.stderr));
    let (_, from, _) = codec_unit_line(&cold).unwrap_or_else(|| panic!("{}", text(&cold.stderr)));

    // Step 1: grow `a` past its slot so the codec section relocates while
    // today's key and the module key both hit the codec unit's end facts.
    let ones = vec!["1"; 3000].join(", ");
    edit(
        &directory,
        "a/a.lsc",
        "pub fn small",
        &format!("pub fn big() -> int:\n  xs = [{ones}]\n  xs.length()\n\npub fn small"),
    );
    let grown = mk_build(&directory, &cache, &verify_vars);
    assert!(grown.status.success(), "grown failed:\n{}", text(&grown.stderr));
    let (_, moved, _) = codec_unit_line(&grown).unwrap_or_else(|| panic!("{}", text(&grown.stderr)));
    assert!(moved > from, "codecs did not relocate ({from} -> {moved}):\n{}", text(&grown.stderr));
    assert!(codecs_hit(&grown), "codecs did not hit:\n{}", text(&grown.stderr));
    assert!(
        !text(&grown.stderr).contains("lsc build: check end-miss the json codecs"),
        "codec end facts missed:\n{}",
        text(&grown.stderr)
    );
    let end_kept: usize = mk_lines(&grown, "check end facts: ")
        .first()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("missing check end facts line:\n{}", text(&grown.stderr)));
    let grown_line = mk_verify_line(&grown).unwrap_or_else(|| panic!("{}", text(&grown.stderr)));
    assert!(grown_line.contains("0 differences, 0 lost reuse"), "unexpected lost reuse:\n{grown_line}");
    let both_compared: usize = grown_line
        .split("; ")
        .find_map(|part| part.strip_suffix(" compared where both keys hit other entries"))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("missing both_compared in:\n{grown_line}"));
    assert_eq!(
        both_compared, end_kept,
        "codec unit was not decoded/compared in checkModuleEnds both-keys path (expected {end_kept}):\n{grown_line}"
    );

    // Step 2: flip `quiet` in `a` to wait so today's D moves and every untouched
    // unit (including the codec unit) hits only its module end key.
    edit(
        &directory,
        "a/a.lsc",
        "fn quiet() -> int:\n  0",
        "fn quiet() -> int:\n  ch = Channel<int>(capacity: 1)\n  _ <= ch.send(1)\n  _ <= ch.receive()\n  0",
    );
    let waits = mk_build(&directory, &cache, &verify_vars);
    assert!(waits.status.success(), "waits failed:\n{}", text(&waits.stderr));
    let waits_line = mk_verify_line(&waits).unwrap_or_else(|| panic!("{}", text(&waits.stderr)));
    assert!(waits_line.contains("0 differences, 0 lost reuse"), "unexpected diff/lost:\n{waits_line}");
    let compared: usize = waits_line
        .split('(')
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("missing compared count in:\n{waits_line}"));
    let parse_first = |tag: &str| -> usize {
        waits_line
            .split(tag)
            .nth(1)
            .and_then(|s| s.split('/').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("missing {tag} in:\n{waits_line}"))
    };
    let end_new = parse_first("end ");
    let uses_new = parse_first("uses ");
    assert!(end_new >= end_kept, "expected codec unit among end_new ({end_new} < {end_kept}):\n{waits_line}");
    assert_eq!(
        compared,
        end_new + uses_new,
        "a new-key-only end hit (codec unit) was skipped instead of decoded/compared:\n{waits_line}"
    );
}

/// Regression test for `checkCodecParts` folding the codecs' waiting bits and
/// methods digest into `checkModuleContentDigest` under `LSC_MODULE_KEYS=on`:
/// - Flipping the waiting bit of a free function whose name appears in codec
///   texts (`typedMissing`) must miss the codec unit under `LSC_MODULE_KEYS=on`
///   and match a cold build (`LSC_BUILD_CACHE=off`) byte for byte.
/// - Changing the signature of an already-present method whose name does not
///   appear in codec texts (`Point.otherMethod` adding `[log]`) must HIT the
///   codec unit under `LSC_MODULE_KEYS=on` (proving `D(first)`, `d`,
///   `checkStructDigests`, and `checkModuleReachFromTexts` do not move), while
///   the exact same signature edit on a method whose name appears in codec
///   texts (`Point.outText` adding `[log]`) must MISS the codec unit via
///   `checkCodecParts`'s `methods` digest and match a cold build byte for byte.
#[test]
fn the_codec_unit_invalidates_on_waits_and_methods_under_module_keys() {
    let directory = scratch("codec-unit-invalidation-on");
    let cache = directory.join("cache");
    std::fs::create_dir_all(directory.join("a")).unwrap();
    let a_v1 = "pub struct Point:\n  x: int\n  y: int = 3\n\n  fn otherMethod(self) -> int:\n    self.x\n\n  fn outText(self) -> int:\n    self.x\n\npub fn typedMissing() -> int:\n  1\n\npub fn small() -> int:\n  1\n";
    // `tags` keeps `Hen` off the flat entry (`CODEC_MAIN`), so its encode
    // entry calls its sure encoder and `outText`, the name (ii-b) edits.
    let main_src = "import lsc/json\nimport a\n\nstruct Hen:\n  name: str\n  tags: List<int> = []\n  eggs: int = 7\n\nfn main[log]():\n  d = json.decode<Hen>(\"{\\\"name\\\":\\\"ada\\\"}\")\n  if d is Hen: log(d.eggs)\n  r = json.encode<Hen>(Hen(name: \"ada\"))\n  if r is str: log(r)\n  log(a.small())\n";
    std::fs::write(directory.join("a/a.lsc"), a_v1).unwrap();
    std::fs::write(directory.join("main.lsc"), main_src).unwrap();

    let on_vars = [("LSC_MODULE_KEYS", "on")];
    let cold = mk_build(&directory, &cache, &on_vars);
    assert!(cold.status.success(), "cold failed:\n{}", text(&cold.stderr));
    assert!(codecs_checked(&cold), "expected cold codec check:\n{}", text(&cold.stderr));

    // Control: editing an unrelated function body (`small`) keeps the codec unit warm.
    edit(&directory, "a/a.lsc", "pub fn small() -> int:\n  1", "pub fn small() -> int:\n  2");
    let warm_hit = mk_build(&directory, &cache, &on_vars);
    assert!(warm_hit.status.success(), "warm_hit failed:\n{}", text(&warm_hit.stderr));
    assert!(codecs_hit(&warm_hit), "control edit should hit codec unit:\n{}", text(&warm_hit.stderr));

    // (i) Flip waiting bit of `typedMissing` (a free-function name appearing in
    // the generated JSON codec ASTs): codec unit must MISS under
    // `LSC_MODULE_KEYS=on` and match cold bytes.
    edit(
        &directory,
        "a/a.lsc",
        "pub fn typedMissing() -> int:\n  1",
        "pub fn typedMissing() -> int:\n  ch = Channel<int>(capacity: 1)\n  _ <= ch.send(1)\n  _ <= ch.receive()\n  1",
    );
    let after_wait = mk_build(&directory, &cache, &on_vars);
    assert!(after_wait.status.success(), "after_wait failed:\n{}", text(&after_wait.stderr));
    assert!(
        codecs_checked(&after_wait),
        "codec unit stale-hit when a codec-named free function flipped waits:\n{}",
        text(&after_wait.stderr)
    );
    let wait_bin = std::fs::read(directory.join("out-mk/out")).unwrap();
    let wait_cold = mk_build(&directory, &directory.join("cache-cold-wait"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(wait_cold.status.success(), "wait_cold failed:\n{}", text(&wait_cold.stderr));
    assert_eq!(wait_bin, std::fs::read(directory.join("out-mk/out")).unwrap());

    // (ii-a) Method-signature control: adding `[log]` to `Point.otherMethod`
    // (a method name NOT appearing in codec texts) must HIT the codec unit,
    // proving `D(first)`, `d`, `checkStructDigests`, and
    // `checkModuleReachFromTexts` all stay identical across this edit.
    edit(
        &directory,
        "a/a.lsc",
        "  fn otherMethod(self) -> int:\n    self.x\n",
        "  fn otherMethod[log](self) -> int:\n    self.x\n",
    );
    let after_other_method = mk_build(&directory, &cache, &on_vars);
    assert!(
        after_other_method.status.success(),
        "after_other_method failed:\n{}",
        text(&after_other_method.stderr)
    );
    assert!(
        codecs_hit(&after_other_method),
        "non-codec method signature edit should hit codec unit:\n{}",
        text(&after_other_method.stderr)
    );

    // (ii-b) The exact same signature edit (`[log]`) on already-present
    // `Point.outText` (whose name appears in codec texts, with `Point` and
    // `int` already seeded in `checkModuleReachFromTexts`): only
    // `checkCodecParts`'s `methods` digest moves the codec unit key.
    edit(
        &directory,
        "a/a.lsc",
        "  fn outText(self) -> int:\n    self.x\n",
        "  fn outText[log](self) -> int:\n    self.x\n",
    );
    let after_method = mk_build(&directory, &cache, &on_vars);
    assert!(after_method.status.success(), "after_method failed:\n{}", text(&after_method.stderr));
    assert!(
        codecs_checked(&after_method),
        "codec unit stale-hit when a codec-named method signature changed:\n{}",
        text(&after_method.stderr)
    );
    let method_bin = std::fs::read(directory.join("out-mk/out")).unwrap();
    let method_cold =
        mk_build(&directory, &directory.join("cache-cold-method"), &[("LSC_BUILD_CACHE", "off")]);
    assert!(method_cold.status.success(), "method_cold failed:\n{}", text(&method_cold.stderr));
    assert_eq!(method_bin, std::fs::read(directory.join("out-mk/out")).unwrap());
}
