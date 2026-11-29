//! `lsc fix --saturate`: an opt-in flag that writes
//! `saturate` at the plain counter's step and at three more shapes, each
//! its own rule, and makes no other rewrite. Plain `lsc fix` and `lsc
//! migrate` leave every new shape as an error (tests/m21_fix_saturate.rs
//! pins plain `lsc fix`'s own output). Each near miss of the overflow rule keeps its error under the flag too, a program that compiles is not
//! changed, one run settles a chain across shapes, and each edit is an
//! `edit` record in the diagnostics log.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use cpu_limit::CheckedOutput;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A project of its own: its `.git` makes it the root `lsc fix` logs in,
/// and holds a HEAD on branch `main` at `COMMIT`, which the diagnostics
/// log's `edit` records name.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiler_lsc2_fix_saturate_flag").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git/refs/heads")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(dir.join(".git/refs/heads/main"), format!("{COMMIT}\n")).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// `args` in `dir`, with the fix log off (edits on the terminal) and the
/// diagnostics log in `dir`. Pin the automatic-fix gate off independently
/// of the runner's environment; explicit `lsc fix` still runs.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_FIX_LOG", "off")
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", dir.join("log/diagnostics.jsonl"))
        .args(args)
        .checked_output()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// The counter's note, today's word for word, for `name` stepped by `k`.
fn counter_note(name: &str, k: &str) -> String {
    format!(
        "`{name}.add({k}, saturate)` stops at `int.max`, 9223372036854775807, instead of overflowing; if reaching it is a bug, write `{name}.add({k}, checked)` and handle `null`"
    )
}

/// A counter that steps by 3 and resets: plain `lsc fix` leaves it.
const STEPS: &str = "fn main[log]():\n  let fails = 0\n  let going = true\n  while going:\n    now fails = fails + 3\n    if fails > 7: now fails = 0\n    now going = fails != 6\n  _ <= log.out(fails)\n";

/// A deadline from a timeout passed in, and one from a local reading.
const DEADLINE: &str = "fn due[clock](timeout_ms: int) -> int:\n  clock.monoMs() + timeout_ms\n\nfn later[clock](wait: int) -> int:\n  started = clock.nowMs()\n  deadline = wait + started\n  deadline\n\nfn main[clock, log]():\n  _ <= log.out(due(5) > 0)\n  _ <= log.out(later(5) > 0)\n";

/// The survey's test check.
const TEST_CHECK: &str = "import lsc/testing.{expectEqual}\n\nstruct Load:\n  shrunk: int\n  gate_held: int\n\nfn load(a: int, b: int) -> Load:\n  Load(shrunk: a, gate_held: b)\n\ndescribe \"load\":\n  it \"sums\":\n    ld = load(3, 4)\n    expectEqual(ld.shrunk + ld.gate_held, 7)!\n";

#[test]
fn a_counter_that_steps_by_three_and_resets_is_written_with_todays_note() {
    let dir = workspace("steps", &[("main.lsc", STEPS)]);
    let plain = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(plain.status.code(), Some(1), "{}", text(&plain.stderr));
    assert_eq!(read(&dir, "main.lsc"), STEPS, "plain `lsc fix` leaves it");
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(read(&dir, "main.lsc"), STEPS.replace("fails + 3", "fails.add(3, saturate)"));
    assert!(err.contains(&format!("main.lsc:5: note: {}\n", counter_note("fails", "3"))), "{err}");
    assert!(err.contains("lsc fix: saturate-counter-steps at 1 place: "), "{err}");
    assert!(err.contains("lsc fix --saturate: 1 round of checks wrote them\n"), "{err}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
}

#[test]
fn a_plain_counter_gets_the_plain_rule_under_the_flag_too() {
    let main = "fn main[log]():\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  _ <= log.out(runs)\n";
    let dir = workspace("plain-counter", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main.replace("runs + 1", "runs.add(1, saturate)"));
    assert!(err.contains(&format!("main.lsc:4: note: {}\n", counter_note("runs", "1"))), "{err}");
    assert!(err.contains("lsc fix: saturate-counter at 1 place: "), "{err}");
}

#[test]
fn deadline_sums_are_written_with_both_ends_in_the_note() {
    let dir = workspace("deadline", &[("main.lsc", DEADLINE)]);
    let plain = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(plain.status.code(), Some(1), "{}", text(&plain.stderr));
    assert_eq!(read(&dir, "main.lsc"), DEADLINE, "plain `lsc fix` leaves them");
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(
        read(&dir, "main.lsc"),
        DEADLINE
            .replace("clock.monoMs() + timeout_ms", "clock.monoMs().add(timeout_ms, saturate)")
            .replace("wait + started", "started.add(wait, saturate)")
    );
    assert!(
        err.contains("main.lsc:2: note: `clock.monoMs().add(timeout_ms, saturate)` stops at `int.max` (the far future) or `int.min` (the far past) instead of overflowing; if `timeout_ms` can't be that large, write `clock.monoMs().add(timeout_ms, checked)` and handle `null`\n"),
        "{err}"
    );
    assert!(err.contains("main.lsc:6: note: `started.add(wait, saturate)` stops at `int.max`"), "{err}");
    assert!(err.contains("lsc fix: saturate-deadline at 2 places: "), "{err}");
}

#[test]
fn a_test_check_is_written_only_in_a_test_file() {
    let dir = workspace("test-check", &[("load.test.lsc", TEST_CHECK)]);
    let plain = lsc(&dir, &["fix", "load.test.lsc"]);
    assert_eq!(plain.status.code(), Some(1), "{}", text(&plain.stderr));
    assert_eq!(read(&dir, "load.test.lsc"), TEST_CHECK, "plain `lsc fix` leaves it");
    let fixed = lsc(&dir, &["fix", "--saturate", "load.test.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(
        read(&dir, "load.test.lsc"),
        TEST_CHECK.replace("ld.shrunk + ld.gate_held", "ld.shrunk.add(ld.gate_held, saturate)")
    );
    assert!(
        err.contains("load.test.lsc:13: note: `ld.shrunk.add(ld.gate_held, saturate)` stops at `int.max` or `int.min` instead of overflowing, and the check fails there unless it expects that value\n"),
        "{err}"
    );
    assert!(err.contains("lsc fix: saturate-test-check at 1 place: "), "{err}");
    let tested = lsc(&dir, &["test", "load.test.lsc"]);
    assert!(tested.status.success(), "{}{}", text(&tested.stdout), text(&tested.stderr));
}

#[test]
fn one_run_settles_a_chain_across_shapes() {
    // A widened counter feeds a deadline: both are written in one run, and
    // a second run finds nothing.
    let main = "fn wait[clock]() -> int:\n  let tries = 0\n  let going = true\n  while going:\n    now tries = tries + 2\n    now going = tries < 10\n  deadline = clock.monoMs() + tries\n  deadline\n\nfn main[clock, log]():\n  _ <= log.out(wait() > 0)\n";
    let dir = workspace("chain", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("tries + 2", "tries.add(2, saturate)")
            .replace("clock.monoMs() + tries", "clock.monoMs().add(tries, saturate)")
    );
    assert!(err.contains("lsc fix: saturate-counter-steps at 1 place: "), "{err}");
    assert!(err.contains("lsc fix: saturate-deadline at 1 place: "), "{err}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    let again = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(text(&again.stderr), "");
}

/// Each function holds one near miss of the overflow rule, which keeps its
/// overflow error under `--saturate`: (line, what). A reading less a
/// reading, `readingLessReading`, the checker proves, as readings are
/// never negative: it gets no edit either.
const NEAR_MISSES: &str = "struct Box:
  mut n: int

fn byNine() -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 9
    now going = n < 30
  n

fn field() -> int:
  mut b = Box(n: 0)
  let going = true
  while going:
    now b.n = b.n + 1
    now going = b.n < 3
  b.n

fn twoReadings[clock]() -> int:
  clock.monoNs() + clock.monoNs()

fn readingLessReading[clock]() -> int:
  clock.nowMs() - clock.monoMs()

fn readingTimes[clock](k: int) -> int:
  clock.monoMs() * k

fn rebound[clock](d: int) -> int:
  let t = clock.monoMs()
  now t = clock.monoMs()
  t + d

fn throughParameter(t: int, d: int) -> int:
  t + d

fn elapsedSinceParameter[clock](ttl_ms: int) -> int:
  clock.nowMs() - ttl_ms

fn elapsedSinceLocal[clock](given: int) -> int:
  started = given
  clock.monoMs() - started

fn index(text: str, at: int) -> int:
  b = text.bytes()
  b.get(at + 2) ?: 0

struct Fake:
  t: int

  fn monoMs(self) -> int:
    self.t

fn clockParameter(clock: Fake, d: int) -> int:
  clock.monoMs() + d

fn clockLocal(t: int, d: int) -> int:
  clock = Fake(t: t)
  clock.monoMs() + d

fn resetToInput(k: int) -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 2
    if n > 5: now n = k
    now going = n < 3
  n

fn variableStep(k: int in 0..10) -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 2
    now n = n + k
    now going = n < 30
  n

fn main[clock, log]():
  _ <= log.out(byNine())
  _ <= log.out(field())
  _ <= log.out(twoReadings() > 0)
  _ <= log.out(readingLessReading() > 0)
  _ <= log.out(readingTimes(2) > 0)
  _ <= log.out(rebound(1) > 0)
  _ <= log.out(throughParameter(1, 2))
  _ <= log.out(elapsedSinceParameter(1) > 0)
  _ <= log.out(elapsedSinceLocal(1) > 0)
  _ <= log.out(index(\"abcd\", 0))
  _ <= log.out(clockParameter(Fake(t: 1), 2))
  _ <= log.out(clockLocal(1, 2))
  _ <= log.out(resetToInput(1))
  _ <= log.out(variableStep(1))
";

const NEAR_MISS_LINES: [(u32, &str); 13] = [
    (8, "a step of 9"),
    (16, "a field counter"),
    (21, "r + r"),
    (27, "r * x"),
    (32, "a reading rebound"),
    (35, "a reading through a parameter"),
    (38, "clock.nowMs() - ttl_ms"),
    (42, "clock.monoMs() - started"),
    (46, "an index `at + 2`"),
    (55, "clock shadowed by a parameter"),
    (59, "clock shadowed by a local"),
    (65, "a counter reset to a non-literal"),
    (74, "a counter stepped by a variable"),
];

/// Test checks that miss: a site in a larger `actual`, a site in
/// `expected` too, a site passed to a call, a site in `expect`.
const TEST_NEAR_MISSES: &str = "import lsc/testing.{expect, expectEqual}

fn parse(n: int) -> int:
  n

fn three() -> int:
  3

describe \"near misses\":
  it \"larger actual\":
    a = three()
    b = three()
    c = three()
    expectEqual(a + b - c, 3)!

  it \"site in expected\":
    a = three()
    b = three()
    expectEqual(a + b, a + b)!

  it \"passed to a call\":
    n = three()
    expectEqual(parse(n + 1), 4)!

  it \"in expect\":
    a = three()
    b = three()
    expect(a + b > 5, \"sum\")!
";

const TEST_NEAR_MISS_LINES: [(u32, &str); 4] =
    [(14, "a + b - c"), (19, "a site in expected"), (23, "parse(n + 1)"), (28, "expect(a + b > 5)")];

fn assert_errors_kept(err: &str, file: &str, lines: &[(u32, &str)]) {
    for (line, what) in lines {
        let at = format!("{file}:{line}:");
        let found = err.lines().find(|l| l.starts_with(&at) && l.contains("error: cannot prove that"));
        assert!(found.is_some(), "{what}: no overflow error at {at}\n{err}");
    }
}

#[test]
fn every_near_miss_keeps_its_error_under_the_flag() {
    let dir = workspace("near-misses", &[("main.lsc", NEAR_MISSES), ("near.test.lsc", TEST_NEAR_MISSES)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "main.lsc"), NEAR_MISSES, "no edit:\n{err}");
    assert!(!err.contains("note:"), "{err}");
    assert_errors_kept(&err, "main.lsc", &NEAR_MISS_LINES);
    assert!(err.contains("lsc fix --saturate: no overflow site above qualified for `saturate`"), "{err}");
    let tests = lsc(&dir, &["fix", "--saturate", "near.test.lsc"]);
    let err = text(&tests.stderr);
    assert_eq!(tests.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "near.test.lsc"), TEST_NEAR_MISSES, "no edit:\n{err}");
    assert!(!err.contains("note:"), "{err}");
    assert_errors_kept(&err, "near.test.lsc", &TEST_NEAR_MISS_LINES);
}

#[test]
fn a_test_check_outside_a_test_file_keeps_its_error() {
    // The same `expectEqual` in a plain source is code, not a test.
    let main = "import lsc/testing\n\nfn sum(a: int, b: int) -> null | testing.NotEqual:\n  testing.expectEqual(a + b, 7)\n\nfn main[log]():\n  _ <= log.out(sum(3, 4) is null)\n";
    let dir = workspace("not-a-test", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main, "no edit:\n{err}");
    assert!(!err.contains("note:"), "{err}");
    assert!(err.contains("main.lsc:4:25: error: cannot prove that `+` does not overflow `int`"), "{err}");
}

#[test]
fn a_test_check_through_the_module_name_is_written_too() {
    let source = "import lsc/testing\n\nfn three() -> int:\n  3\n\ndescribe \"sum\":\n  it \"adds\":\n    a = three()\n    b = three()\n    testing.expectEqual(a + b, 6)!\n";
    let dir = workspace("test-check-module", &[("sum.test.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "sum.test.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(read(&dir, "sum.test.lsc"), source.replace("a + b, 6", "a.add(b, saturate), 6"));
    assert!(err.contains("lsc fix: saturate-test-check at 1 place: "), "{err}");
}

#[test]
fn plain_fix_and_migrate_never_make_the_new_shapes() {
    for (name, file, source) in [
        ("plain-steps", "main.lsc", STEPS),
        ("plain-deadline", "main.lsc", DEADLINE),
        ("plain-test-check", "load.test.lsc", TEST_CHECK),
    ] {
        let dir = workspace(name, &[(file, source)]);
        for args in [vec!["fix", file], vec!["fix", "--check", file], vec!["migrate", file]] {
            let out = lsc(&dir, &args);
            let err = text(&out.stderr);
            assert_eq!(read(&dir, file), source, "{args:?} changed {file}:\n{err}");
            assert!(!err.contains("saturate-counter-steps"), "{args:?}: {err}");
            assert!(!err.contains("saturate-deadline"), "{args:?}: {err}");
            assert!(!err.contains("saturate-test-check"), "{args:?}: {err}");
        }
    }
}

#[test]
fn a_program_that_compiles_is_not_changed() {
    // Sites the checker proves: a bounded counter, a reading less a
    // literal, a guarded sum in a test.
    let main = "fn main[clock, log]():\n  let i = 0\n  while i < 10:\n    now i = i + 2\n  ago = clock.nowMs() - 5000\n  _ <= log.out(i)\n  _ <= log.out(ago < clock.nowMs())\n";
    let dir = workspace("compiles", &[("main.lsc", main)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stderr), "");
    assert_eq!(read(&dir, "main.lsc"), main);
}

#[test]
fn the_flag_does_not_mix_with_other_fixes() {
    let dir = workspace("mix", &[("main.lsc", STEPS)]);
    for other in ["--prod", "--fmt", "--fluent", "--docstrings", "--str"] {
        let out = lsc(&dir, &["fix", "--saturate", other, "main.lsc"]);
        assert_eq!(out.status.code(), Some(1), "{other}");
        assert!(
            text(&out.stderr).contains("lsc fix: `--saturate` makes only the saturate rewrites and does not mix with `--prod`, `--fmt`, `--fluent`, `--flag-catch`, `--docstrings` or `--str`: run `lsc fix` with those apart"),
            "{other}: {}",
            text(&out.stderr)
        );
        assert_eq!(read(&dir, "main.lsc"), STEPS, "{other}");
    }
}

#[test]
fn a_file_that_needs_another_fix_first_is_refused_unwritten() {
    // `fs.read` is held and never used, which plain `lsc fix` removes:
    // `--saturate` makes no such edit, so it writes nothing.
    let main = STEPS.replace("fn main[log]():", "fn main[log, fs.read]():");
    let dir = workspace("needs-fix", &[("main.lsc", &main)]);
    let out = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
    assert!(
        err.contains("lsc fix --saturate: main.lsc needs other repairs of `lsc fix` first, which `--saturate` does not make, so it wrote nothing: run `lsc fix main.lsc`, then `lsc fix --saturate main.lsc`"),
        "{err}"
    );
}

#[test]
fn each_edit_is_a_record_in_the_diagnostics_log() {
    let dir = workspace("records", &[("main.lsc", DEADLINE)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let log = read(&dir, "log/diagnostics.jsonl");
    let edits: Vec<&str> = log.lines().filter(|l| l.contains("\"outcome\":\"edit\"")).collect();
    assert_eq!(edits.len(), 2, "{log}");
    for edit in &edits {
        assert!(edit.contains("\"fix_gate\":\"off_lsc_fix\""), "{edit}");
    }
    let file = std::fs::canonicalize(dir.join("main.lsc")).unwrap();
    let file = file.to_str().unwrap();
    for (line, written) in
        [(2, "clock.monoMs().add(timeout_ms, saturate)"), (6, "started.add(wait, saturate)")]
    {
        let want = format!(
            "\"rule\":\"saturate-deadline\",\"file\":\"{file}\",\"line\":{line},\"commit\":\"{COMMIT}\",\"written\":\"{written}\"}}"
        );
        assert!(
            edits.iter().any(|e| e.contains(&want) && e.contains("\"command\":\"fix\"")),
            "{want}\n{log}"
        );
    }
    // `--check` writes no source, so it logs no edit.
    let dir = workspace("records-check", &[("main.lsc", DEADLINE)]);
    let would = lsc(&dir, &["fix", "--check", "--saturate", "main.lsc"]);
    assert_eq!(would.status.code(), Some(3), "{}", text(&would.stderr));
    let log = std::fs::read_to_string(dir.join("log/diagnostics.jsonl")).unwrap_or_default();
    assert!(!log.contains("\"outcome\":\"edit\""), "{log}");
}

#[test]
fn migrate_list_names_the_flag_for_the_opt_in_fixes() {
    let dir = workspace("list", &[]);
    let out = lsc(&dir, &["migrate", "--list"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for id in ["saturate-counter-steps", "saturate-deadline", "saturate-test-check"] {
        let line = stdout
            .lines()
            .find(|l| l.starts_with(&format!("{id} ")))
            .unwrap_or_else(|| panic!("{id}\n{stdout}"));
        assert!(line.contains(" fix (lsc fix --saturate): "), "{line}");
    }
    let plain = stdout.lines().find(|l| l.starts_with("saturate-counter ")).unwrap();
    assert!(plain.contains(" fix (lsc fix too): "), "{plain}");
}

/// The `edit` records of `dir`'s diagnostics log.
fn edit_records(dir: &Path) -> Vec<String> {
    let log = std::fs::read_to_string(dir.join("log/diagnostics.jsonl")).unwrap_or_default();
    log.lines().filter(|l| l.contains("\"outcome\":\"edit\"")).map(str::to_string).collect()
}

/// A widened counter in a function of its own, its step on line 5.
const COUNTS: &str = "pub fn count() -> int:\n  let n = 0\n  let going = true\n  while going:\n    now n = n + 3\n    now going = n < 9\n  n\n";

#[test]
fn an_edit_in_a_second_file_keeps_that_files_line() {
    let main = "import counts\n\nfn main[log]():\n  _ <= log.out(counts.count())\n";
    let dir = workspace("second-file", &[("main.lsc", main), ("counts/value.lsc", COUNTS)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
    assert_eq!(read(&dir, "counts/value.lsc"), COUNTS.replace("n + 3", "n.add(3, saturate)"));
    assert!(err.contains(&format!("counts/value.lsc:5: note: {}\n", counter_note("n", "3"))), "{err}");
    let file = std::fs::canonicalize(dir.join("counts/value.lsc")).unwrap();
    let records = edit_records(&dir);
    assert_eq!(records.len(), 1, "{records:?}");
    let want =
        format!("\"rule\":\"saturate-counter-steps\",\"file\":\"{}\",\"line\":5,", file.to_str().unwrap());
    assert!(records[0].contains(&want), "{want}\n{records:?}");
}

#[test]
fn a_program_whose_second_file_needs_another_fix_is_refused_unwritten() {
    // The imported module's function holds `fs.read` and never uses it,
    // which plain `lsc fix` removes.
    let counts = COUNTS.replace("pub fn count() -> int:", "pub fn count[fs.read]() -> int:");
    let main = "import counts\n\nfn main[fs.read, log]():\n  _ <= log.out(counts.count())\n";
    let dir = workspace("second-file-refused", &[("main.lsc", main), ("counts/value.lsc", &counts)]);
    let out = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
    assert_eq!(read(&dir, "counts/value.lsc"), counts);
    assert!(err.contains("lsc fix --saturate: "), "{err}");
    assert!(
        err.contains(
            " needs other repairs of `lsc fix` first, which `--saturate` does not make, so it wrote nothing"
        ),
        "{err}"
    );
    assert!(edit_records(&dir).is_empty());
}

#[test]
fn a_dependency_folders_edit_is_shown_not_written_and_not_recorded() {
    let main = "import counts\n\nfn total() -> int:\n  let k = 0\n  let going = true\n  while going:\n    now k = k + 2\n    now going = k < 9\n  k\n\nfn main[log]():\n  _ <= log.out(total() + counts.count())\n";
    let main = main.replace("total() + counts.count()", "total().add(counts.count(), saturate)");
    let dir = workspace("dep", &[("main.lsc", &main), ("dep/value.lsc", COUNTS)]);
    let out = lsc(&dir, &["fix", "--saturate", "--dep", "counts=dep", "main.lsc"]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main.replace("k + 2", "k.add(2, saturate)"));
    assert_eq!(read(&dir, "dep/value.lsc"), COUNTS, "a dependency's file is not written");
    // It is shown, with its note, as `lsc fix` shows a dependency's edit.
    assert!(err.contains("dep/value.lsc: would fix (dependency; not written)\n"), "{err}");
    assert!(err.contains(&format!("dep/value.lsc:5: note: {}\n", counter_note("n", "3"))), "{err}");
    let records = edit_records(&dir);
    assert_eq!(records.len(), 1, "{records:?}");
    let file = std::fs::canonicalize(dir.join("main.lsc")).unwrap();
    assert!(
        records[0].contains(&format!("\"file\":\"{}\",\"line\":7,", file.to_str().unwrap())),
        "{records:?}"
    );
}

#[test]
fn a_bare_name_rewrite_is_refused_and_records_nothing() {
    // `lsc fix` writes b's bare `TimedOutError` as the module's renamed
    // `MyTimedOutError` (tests/builtin_names.rs) in a trial pass of its
    // own; `--saturate` writes no such rewrite, so it writes nothing.
    let lib = "struct MyTimedOutError:\n  after: int\n";
    let b = "fn count() -> int:\n  let n = 0\n  let going = true\n  while going:\n    now n = n + 3\n    now going = n < 9\n  n\n\nfn main():\n  t = TimedOutError(after: 3)\n  print(t.after)\n  print(count())\n";
    let dir = workspace("bare", &[("lib/run.lsc", lib), ("tests/b.lsc", b)]);
    let out = lsc(&dir, &["fix", "--saturate", "lib", "tests/b.lsc"]);
    let err = text(&out.stderr);
    assert_eq!(read(&dir, "tests/b.lsc"), b, "{err}");
    assert_eq!(read(&dir, "lib/run.lsc"), lib, "{err}");
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("lsc fix --saturate: tests/b.lsc needs other repairs of `lsc fix` first, which `--saturate` does not make, so it wrote nothing"),
        "{err}"
    );
    assert!(edit_records(&dir).is_empty(), "{err}");
}

#[test]
fn a_run_left_with_no_overflow_error_does_not_ask_for_saturate() {
    let main = "fn main[log]():\n  x: int = \"text\"\n  _ <= log.out(x)\n";
    let dir = workspace("type-error", &[("main.lsc", main)]);
    let out = lsc(&dir, &["fix", "--saturate", "main.lsc"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
    assert!(err.contains("main.lsc:2:"), "{err}");
    assert!(!err.contains("no overflow site"), "{err}");
}

/// A program of modules whose only change would be an old deadline's label,
/// which `--saturate` does not write: the check after the fix still refuses
/// it, as `lsc check` does. The pass's own check (`Program.fix`) takes the
/// old deadline, so the fix must not reuse it for the check after
/// (fix_sources.lsc, `fxSameAsPrepared`).
#[test]
fn an_old_deadline_under_the_flag_still_fails_the_check_after() {
    let main = "import m\n\nfn main[proc]():\n  await m.run()\n";
    let m = "pub fn run[proc]():\n  p <= proc.start(\"/bin/true\", args: [])\n  if p is Process:\n    r <= p.wait(5000)\n";
    let dir = workspace("old-deadline", &[("main.lsc", main), ("m/m.lsc", m)]);
    let fixed = lsc(&dir, &["fix", "--saturate", "."]);
    let err = text(&fixed.stderr);
    let out = text(&fixed.stdout);
    assert_eq!(fixed.status.code(), Some(1), "stdout {out}\nstderr {err}");
    let all = format!("{out}{err}");
    assert!(
        all.contains("m/m.lsc:4:11: error: `wait` takes its deadline with the `timeout_ms:` label"),
        "stdout {out}\nstderr {err}"
    );
    assert_eq!(read(&dir, "m/m.lsc"), m);
}
