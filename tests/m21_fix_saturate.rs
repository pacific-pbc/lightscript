//! `lsc fix` writes `saturate` for a plain `int` counter, and nothing else
//! (a design decision of Nov 5 2026): the step
//! `now x = x + 1` of a `let` local that starts at a literal and that only
//! that step writes becomes `now x = x.add(1, saturate)`, with a `note:`
//! under its edit. Every near miss keeps its overflow error, whose help
//! names `wrap`, `saturate` and `checked`, and a program that compiles is
//! not changed.
//!
//! Each fixed program runs natively and, where node is on PATH, on node,
//! and the two print the same.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A project of its own: its `.git` makes it the root `lsc fix` logs in
/// (`.lightscript/fix.log`), not the checkout that holds the test's folder.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m21_fix_saturate").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `args` in `dir`, with `lsc fix`'s log in the project, which
/// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env_remove("LSC_FIX_LOG")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// `lsc run <file>` natively and, where node is on PATH, on node: each
/// prints `want` and exits 0.
fn runs_on_both(dir: &Path, file: &str, want: &str) {
    let native = lsc(dir, &["run", file]);
    assert!(native.status.success(), "native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "native");
    if node_available() {
        let node = lsc(dir, &["run", "--target", "node", file]);
        assert!(node.status.success(), "node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "node");
    }
}

/// The note for the step of `name`.
fn note(name: &str) -> String {
    format!(
        "`{name}.add(1, saturate)` stops at `int.max`, 9223372036854775807, instead of overflowing; if reaching it is a bug, write `{name}.add(1, checked)` and handle `null`"
    )
}

/// The note's line on the terminal, for the step of `name` at `file`'s
/// line `line`.
fn noted(file: &str, line: u32, name: &str) -> String {
    format!("{file}:{line}: note: {}\n", note(name))
}

/// The edit of the step of `name` at `file`'s line `line`, `old` the line's text without its
/// indentation, with the rule that wrote it, and its note under it, as the log has them.
fn logged(file: &str, line: u32, old: &str, name: &str, step: &str) -> String {
    let new = old.replace(step, &format!("{name}.add(1, saturate)"));
    format!("{file}:{line}: `{old}` -> `{new}`  [saturate-counter]\n  note: {}\n", note(name))
}

/// The summary's line for the rule, at `places` places.
fn summary(places: usize) -> String {
    let places = if places == 1 { "1 place".to_string() } else { format!("{places} places") };
    format!(
        "lsc fix: saturate-counter at {places}: a plain `int` counter's step that the checker cannot prove fits, `now n = n + 1`, is `now n = n.add(1, saturate)`, with a note\n"
    )
}

/// The log `lsc fix` wrote in `dir`, after its first line, which names
/// the run.
fn log(dir: &Path) -> String {
    let log = read(dir, ".lightscript/fix.log");
    log.split_once('\n').unwrap().1.to_string()
}

/// The prefix of a unitless integer's overflow-mode help line, before concrete operands or placeholders.
const MODES: &str = "help: name what happens on overflow: `";

/// `FOREVER`'s counter step as the error's line and its help write it.
const RUNS_MODES: &str = "help: name what happens on overflow: `runs.add(1, wrap)`, `runs.add(1, saturate)`, or `runs.add(1, checked)`";

/// The Overflow doc's own example: a count with no limit.
const FOREVER: &str = "fn main[log]():\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  _ <= log.out(runs)\n";

#[test]
fn a_plain_counter_gets_saturate_and_a_note_under_its_edit() {
    let dir = workspace("forever", &[("forever.lsc", FOREVER)]);
    let check = lsc(&dir, &["check", "forever.lsc"]);
    let err = text(&check.stderr);
    assert!(err.contains("forever.lsc:4:21: error: cannot prove that `+` does not overflow `int`"), "{err}");
    assert!(err.contains(RUNS_MODES), "{err}");
    assert!(err.contains("; write `runs.add(1, saturate)`"), "{err}");
    // Check-only prints the note and exact edit, but creates no metadata.
    let edit = logged("forever.lsc", 4, "now runs = runs + 1", "runs", "runs + 1");
    let would = lsc(&dir, &["fix", "--check", "forever.lsc"]);
    assert_eq!(would.status.code(), Some(3), "{}", text(&would.stderr));
    assert_eq!(
        text(&would.stderr),
        format!(
            "forever.lsc: would fix\n{}{}{}lsc fix: would make 1 edit in 1 file, 1 with a note; check only, so no files or logs were written\n",
            noted("forever.lsc", 4, "runs"),
            edit.lines().next().map(|line| format!("{line}\n")).unwrap(),
            summary(1)
        )
    );
    assert!(!dir.join(".lightscript").exists());
    assert_eq!(read(&dir, "forever.lsc"), FOREVER);
    let fixed = lsc(&dir, &["fix", "forever.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        text(&fixed.stderr),
        format!(
            "{}{}lsc fix: made 1 edit in 1 file, 1 with a note; each edit is in .lightscript/fix.log\n",
            noted("forever.lsc", 4, "runs"),
            summary(1)
        )
    );
    assert_eq!(
        log(&dir),
        format!("forever.lsc: fixed\n{edit}{}lsc fix: made 1 edit in 1 file, 1 with a note\n", summary(1))
    );
    assert_eq!(read(&dir, "forever.lsc"), FOREVER.replace("runs + 1", "runs.add(1, saturate)"));
    // A second run finds nothing.
    let again = lsc(&dir, &["fix", "--check", "forever.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(text(&again.stderr), "");
    runs_on_both(&dir, "forever.lsc", "3\n");
}

#[test]
fn every_step_the_check_refuses_is_written_in_one_run() {
    // A typed `let`, an `int64`, a negative start, a step already written
    // with `saturate`, a step with no spaces, and one in a one-line `if`.
    let main = "fn main[log]():\n  let seen = 0\n  let rounds: int = -5\n  let skipped: int64 = 0\n  let going = true\n  while going:\n    now seen = seen+1\n    now rounds = rounds.add(1, saturate)\n    now rounds = rounds + 1\n    if seen % 2 == 0: now skipped = skipped + 1\n    now going = seen < 4\n  _ <= log.out(seen)\n  _ <= log.out(rounds)\n  _ <= log.out(skipped)\n";
    let dir = workspace("steps", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("seen+1", "seen.add(1, saturate)")
            .replace("rounds + 1", "rounds.add(1, saturate)")
            .replace("skipped + 1", "skipped.add(1, saturate)")
    );
    assert_eq!(
        text(&fixed.stderr),
        format!(
            "{}{}{}{}lsc fix: made 3 edits in 1 file, 3 with a note; each edit is in .lightscript/fix.log\n",
            noted("main.lsc", 7, "seen"),
            noted("main.lsc", 9, "rounds"),
            noted("main.lsc", 10, "skipped"),
            summary(3)
        )
    );
    assert_eq!(
        log(&dir),
        format!(
            "main.lsc: fixed\n{}{}{}{}lsc fix: made 3 edits in 1 file, 3 with a note\n",
            logged("main.lsc", 7, "now seen = seen+1", "seen", "seen+1"),
            logged("main.lsc", 9, "now rounds = rounds + 1", "rounds", "rounds + 1"),
            logged("main.lsc", 10, "if seen % 2 == 0: now skipped = skipped + 1", "skipped", "skipped + 1"),
            summary(3)
        )
    );
    runs_on_both(&dir, "main.lsc", "4\n3\n2\n");
}

/// Each function's counter misses one condition of the rule, so its step
/// keeps its error.
const NEAR_MISSES: &str = "fn input() -> int: 7

fn decrement() -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 1
    if n > 5: now n = n - 1
    now going = n < 3
  n

fn byTwo() -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now n = n + 2
    now going = n < 3
  n

fn variable(k: int in 0..10) -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now n = n + k
    now going = n < 3
  n

fn startFromInput() -> int:
  let n = input()
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  n

fn stepFromInput() -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now n = n + input()
    now going = n < 3
  n

fn reset() -> int:
  let n = 0
  let going = true
  while going:
    now n = n + 1
    if n > 5: now n = 0
    now going = n < 3
  n

fn narrow() -> int32:
  let n: int32 = 0
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  n

fn wide() -> uint64:
  let n: uint64 = 0
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  n

fn farStart() -> int:
  let n = 9007199254740993
  let going = true
  while going:
    now n = n + 1
    now going = n < 9007199254740996
  n

fn siblingLet(first: bool) -> int:
  if first:
    let n = input()
    now n = n + 1
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  n

fn loopVariable() -> int:
  for n in [1, 2]:
    pass
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  n

fn closureParameter() -> int:
  f = n => n.mul(2, saturate)
  let n = 0
  let going = true
  while going:
    now n = n + 1
    now going = n < 3
  f(n)

struct Box:
  mut n: int

fn field() -> int:
  mut b = Box(n: 0)
  let going = true
  while going:
    now b.n = b.n + 1
    now going = b.n < 3
  b.n

fn main[log]():
  _ <= log.out(decrement())
  _ <= log.out(byTwo())
  _ <= log.out(variable(1))
  _ <= log.out(startFromInput())
  _ <= log.out(stepFromInput())
  _ <= log.out(reset())
  _ <= log.out(narrow())
  _ <= log.out(wide())
  _ <= log.out(farStart())
  _ <= log.out(siblingLet(true))
  _ <= log.out(loopVariable())
  _ <= log.out(closureParameter())
  _ <= log.out(field())
";

#[test]
fn near_misses_keep_their_error_and_its_help() {
    let dir = workspace("near-misses", &[("main.lsc", NEAR_MISSES)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert_eq!(read(&dir, "main.lsc"), NEAR_MISSES, "no edit:\n{err}");
    assert!(!err.contains("note:"), "{err}");
    // Each counter's step keeps its error, and the error names the modes.
    for (line, ty) in [
        (7, "int"),
        (16, "int"),
        (25, "int"),
        (34, "int"),
        (42, "int"),
        (51, "int"),
        (60, "int32"),
        (68, "uint64"),
        (76, "int"),
        (83, "int"),
        (97, "int"),
        (106, "int"),
        (117, "int"),
    ] {
        let at = format!("main.lsc:{line}:");
        let found = err.lines().find(|l| l.starts_with(&at)).unwrap_or_else(|| panic!("{at}\n{err}"));
        assert!(found.contains(&format!("error: cannot prove that `+` does not overflow `{ty}`")), "{found}");
    }
    assert!(err.contains(MODES), "{err}");
    assert!(err.contains("lsc fix: 13 functions have errors that lsc fix does not repair"), "{err}");
}

#[test]
fn a_program_of_its_own_named_add_keeps_the_error() {
    // `x.add(...)` would be an error beside the program's own `add`.
    let main = format!("fn add(a: int, b: int) -> int: a\n\n{FOREVER}");
    let dir = workspace("own-add", &[("main.lsc", &main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
    assert!(
        text(&fixed.stderr).contains("main.lsc:6:21: error: cannot prove that `+` does not overflow `int`")
    );
}

#[test]
fn a_step_of_another_shape_keeps_the_error() {
    // Only `x + 1` as the whole value, the counter on the left, is the
    // counter's step: not `1 + x`, and not `x + 1 + 0`, whose `x + 1` is
    // not the statement's value.
    for (name, step, col) in [("one-plus", "1 + runs", 18), ("plus-more", "runs + 1 + 0", 21)] {
        let main = FOREVER.replace("runs + 1", step);
        let dir = workspace(name, &[("main.lsc", &main)]);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
        assert_eq!(read(&dir, "main.lsc"), main, "{step}");
        let stderr = text(&fixed.stderr);
        let error = format!("main.lsc:4:{col}: error: cannot prove that `+` does not overflow `int`");
        assert!(stderr.contains(&error), "{step}: {stderr}");
        // Both name the counter first: `1 + runs` as `runs.add(1, ...)`, and
        // `runs + 1 + 0` at its inner `runs + 1`.
        assert!(stderr.contains(RUNS_MODES), "{step}: {stderr}");
    }
}

#[test]
fn a_program_that_compiles_is_not_changed() {
    // Counters the checker proves: in a `for` loop, the step of
    // `while i < 10:`, one under a guard; and one already written with
    // `saturate`.
    let main = "fn main[log]():\n  let n = 0\n  for x in [1, 2, 3]:\n    now n = n + 1\n  let i = 0\n  while i < 10:\n    now i = i + 1\n  let m = 5\n  if m < 1000: now m = m + 1\n  let s = 0\n  let going = true\n  while going:\n    now s = s.add(1, saturate)\n    now going = s < 3\n  _ <= log.out(n)\n  _ <= log.out(i)\n  _ <= log.out(m)\n  _ <= log.out(s)\n";
    let dir = workspace("compiles", &[("main.lsc", main)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stderr), "");
    assert_eq!(read(&dir, "main.lsc"), main);
}

#[test]
fn a_counter_in_a_function_with_another_error_is_written_and_counted() {
    // The check reaches the step before the other error: an error that
    // is not a proof stops the check of its function.
    let main = "fn broken() -> int:\n  let n = 0\n  while true:\n    now n = n + 1\n    if n > 2: break\n  x: int = \"text\"\n  n\n\nfn main[log]():\n  _ <= log.out(broken())\n";
    let dir = workspace("set-aside", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert_eq!(read(&dir, "main.lsc"), main.replace("n + 1", "n.add(1, saturate)"));
    assert!(err.contains(&note("n")), "{err}");
    assert!(err.contains("main.lsc:6:12: error: expected `int`, found `str`\n"), "{err}");
    assert!(
        err.contains("lsc fix: 1 function has an error that lsc fix does not repair, so it rewrote no old spelling in it but wrote 1 counter step with `saturate` there, and fixed the rest;"),
        "{err}"
    );
}

#[test]
fn each_file_of_a_package_gets_its_own_edits_and_notes() {
    // The fix joins a package's files into one program: each note goes
    // back to its file and its line there.
    let counts = "pub fn forever() -> int:\n  let ticks = 0\n  while true:\n    now ticks = ticks + 1\n    if ticks > 2: break\n  ticks\n";
    let main = "import counts\n\nfn main[log]():\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  _ <= log.out(runs)\n  _ <= log.out(counts.forever())\n";
    let dir = workspace("package", &[("main.lsc", main), ("counts/value.lsc", counts)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    let log = log(&dir);
    for (file, line, name) in [("main.lsc", 6, "runs"), ("counts/value.lsc", 4, "ticks")] {
        assert!(err.contains(&noted(file, line, name)), "{file}\n{err}");
        let step = format!("{name} + 1");
        let edit = logged(file, line, &format!("now {name} = {step}"), name, &step);
        assert!(log.contains(&format!("{file}: fixed\n{edit}")), "{edit}\n{log}");
    }
    assert!(
        err.ends_with(&format!(
            "{}lsc fix: made 2 edits in 2 files, 2 with a note; each edit is in .lightscript/fix.log\n",
            summary(2)
        )),
        "{err}"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("runs + 1", "runs.add(1, saturate)"));
    assert_eq!(read(&dir, "counts/value.lsc"), counts.replace("ticks + 1", "ticks.add(1, saturate)"));
    runs_on_both(&dir, "main.lsc", "3\n3\n");
}

#[test]
fn a_counter_the_loop_bounds_is_not_changed() {
    // The loop-counter proofs (1C, which landed first):
    // a `while` loop bounded by a length bounds the counters its body
    // raises, so the check proves `n + 1` and `lsc fix` writes nothing.
    let main = "fn big(xs: List<int>) -> int:\n  let i = 0\n  let n = 0\n  while i < xs.length():\n    if xs[i] > 1: now n = n + 1\n    now i = i + 1\n  n\n\nfn main[log]():\n  _ <= log.out(big([1, 2, 3]))\n";
    let dir = workspace("bounded", &[("main.lsc", main)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stderr), "");
    assert_eq!(read(&dir, "main.lsc"), main);
    runs_on_both(&dir, "main.lsc", "2\n");
}
