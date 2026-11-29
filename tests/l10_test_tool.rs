//! L10, the built-in test tool (docs/l10-test-tool.md): `.test.lsc` files
//! hold `describe` and `it` blocks; `lsc test` builds a folder's test files
//! with its other files, runs every `it` with fresh setup, prints nothing
//! for a pass and one block for each failure, with the command that reruns
//! it, and picks tests by name or by `file:line`. Every build of a folder
//! without `--tests` leaves its test files out; a test file named on the
//! command line is still read.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh folder for one test, with its own cache home beside the tree,
/// removed when the test ends.
struct Fresh(PathBuf);

impl std::ops::Deref for Fresh {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fresh(name: &str) -> Fresh {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l10_test_tool")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tree")).unwrap();
    Fresh(dir.canonicalize().unwrap())
}

fn write(dir: &Path, path: &str, source: &str) {
    let path = dir.join("tree").join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, source).unwrap();
}

/// `lsc <command> <args>` in `dir/tree`, with `dir/cache` as its cache home.
fn lsc(dir: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg(command)
        .args(args)
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .output()
        .unwrap()
}

/// The code under test and its tests: three pass and two fail.
const COUNTER: &str = "struct Counter:
  count: int in 0..1000

  fn bump(mut self):
    c = self.count
    if c < 1000: now self.count = c + 1
";

const COUNTER_TESTS: &str = "import lsc/testing.{expect, expectEqual}

error struct Other:
  message: str

fn fails() -> null | Other:
  Other(message: \"boom\")

describe \"Counter\":
  mut c = Counter(count: 0)
  it \"starts at zero\":
    expectEqual(c.count, 0)!

  it \"counts up\":
    now c.bump()
    expectEqual(c.count, 2)!

  describe \"when bumped twice\" {
    now c.bump()
    now c.bump()
    it \"is two\" { expect(c.count == 2, \"two\")! }
    it \"passes up other errors\" { fails()! }
  }

it \"stands alone\":
  expectEqual(\"a/./b\".replace(\"/./\", \"/\"), \"a/b\")!
";

fn counter(dir: &Path) {
    write(dir, "counter/counter.lsc", COUNTER);
    write(dir, "counter/counter.test.lsc", COUNTER_TESTS);
}

/// A failure whose message has several lines prints each as a line,
/// indented under the first, not as one line with its breaks escaped:
/// that one line held the message's `help:` too, so a filter of lsc's
/// `help:` lines dropped the message with it.
#[test]
fn a_failure_message_of_several_lines_prints_as_lines() {
    let dir = fresh("lines");
    write(
        &dir,
        "lines/lines.test.lsc",
        "error struct Fail:\n  message: str\n\nfn fails() -> null | Fail:\n  Fail(message: \"the first line\\n  help: the second\")\n\ndescribe \"lines\":\n  it \"says two\":\n    fails()!\n",
    );
    let out = lsc(&dir, "test", &["lines"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    assert!(
        stdout.contains(
            "  lines/lines.test.lsc:8: Fail: the first line\n      help: the second\n  rerun: lsc test lines --name 'lines says two'\n"
        ),
        "{stdout}"
    );
    assert!(!stdout.contains("\\n"), "an escaped line break: {stdout}");
}

/// One tally drives the summary and the exit status: a test build that
/// fails counts at least one failure, even where its output's last line,
/// as `lsc test` reads its counts, says it had none. This build prints
/// `4 passed, 0 failed` and then dies by SIGKILL; the summary counts it
/// as a failure, and the run exits 1. Before, the summary said `4 passed,
/// 0 failed` while the run exited 1.
#[test]
fn a_failed_build_counts_a_failure_whatever_its_last_line_says() {
    let dir = fresh("tally");
    write(
        &dir,
        "hang/hang.test.lsc",
        "describe \"dies\" [log, proc]:\n  it \"says its counts, then dies\":\n    _ <= log.out(\"4 passed, 0 failed\")\n    _ <= proc.output(\"/bin/kill\", args: [\"-s\", \"KILL\", proc.selfPid().text()], timeout_ms: 5000)\n",
    );
    let out = lsc(&dir, "test", &["hang"]);
    let stdout = text(&out.stdout);
    let all = stdout.clone() + &text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{all}");
    let summary = stdout.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
    assert!(summary.contains(", 1 failed"), "the summary: {summary}\n{all}");
}

/// The message's other escapes: a tab prints as a tab, a backslash
/// written before an `n` stays a backslash and an `n`, and another
/// control character stays as its escape, as the debug text writes it.
/// A skip's message of several lines prints as one `SKIP` line and its
/// later lines indented under it, as a failure's does.
#[test]
fn a_failure_messages_tab_backslash_and_escape_and_a_skips_lines() {
    let dir = fresh("escapes");
    write(
        &dir,
        "esc/esc.test.lsc",
        "import lsc/testing\n\nerror struct Fail:\n  message: str\n\nfn fails() -> null | Fail:\n  Fail(message: \"a\\tb \\\\n c\\u{7}d\")\n\ndescribe \"esc\":\n  it \"escapes\":\n    fails()!\n  it \"skips\":\n    testing.skip(\"no host\\n  help: run it on one\")!\n",
    );
    let out = lsc(&dir, "test", &["esc"]);
    let stdout = text(&out.stdout);
    let all = stdout.clone() + &text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(stdout.contains(": Fail: a\tb \\n c\\u{7}d\n"), "the escapes: {stdout}");
    assert!(all.contains("SKIP esc skips: no host\n      help: run it on one\n"), "the skip: {all}");
}

/// A passing build's skips show under its result line, with a skip's
/// later lines: `lsc test` keeps the lines indented under a
/// `SKIP` line with it (tester.lsc, `skipLinesOf`).
#[test]
fn a_passing_builds_skip_of_several_lines_shows_whole() {
    let dir = fresh("pass-skip");
    write(
        &dir,
        "ps/ps.test.lsc",
        "import lsc/testing\n\ndescribe \"ps\":\n  it \"skips\":\n    testing.skip(\"no host\\n  help: run it on one\")!\n",
    );
    let out = lsc(&dir, "test", &["ps"]);
    let all = text(&out.stdout) + &text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{all}");
    assert!(all.contains("SKIP ps skips: no host\n      help: run it on one\n"), "{all}");
}

/// Each local and parameter of the functions a test build writes (its
/// helpers and its `main`, compiler/lsc2/test_blocks.lsc) is also a name
/// the test file imports: the build still checks and runs, passing, failing
/// and skipping as it does without them. A helper's local `shown` once
/// met an import of `shown` and the build refused it. `args`, a
/// parameter there, is a capability's name, which no file may import.
const WRITTEN_LOCALS: &[&str] = &[
    "after", "arg", "at", "c", "chosen", "counts", "cs", "failed", "failure", "file", "first", "folder",
    "found", "i", "kind", "later", "line", "message", "name", "names", "next", "open", "out", "parts",
    "passed", "place", "places", "quoted", "result", "result0", "result1", "result2", "safe", "shown",
    "skipped", "start", "text", "wanted", "why",
];

#[test]
fn a_test_file_may_import_each_name_a_test_build_binds() {
    let dir = fresh("written-locals");
    let util: String = WRITTEN_LOCALS.iter().map(|n| format!("pub fn {n}() -> int: 7\n\n")).collect();
    write(&dir, "wl/util/util.lsc", &util);
    let test = format!(
        "import lsc/testing\nimport util.{{{}}}\n\nerror struct Fail:\n  message: str\n\nfn fails() -> null | Fail:\n  Fail(message: \"two\\n  lines\")\n\ndescribe \"wl\":\n  it \"passes\":\n    testing.expectEqual(why() + text() + shown(), 21)!\n  it \"fails\":\n    fails()!\n  it \"skips\":\n    testing.skip(\"no host\")!\n",
        WRITTEN_LOCALS.join(", ")
    );
    write(&dir, "wl/wl.test.lsc", &test);
    let out = lsc(&dir, "test", &["wl"]);
    let stdout = text(&out.stdout);
    let all = stdout.clone() + &text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(
        stdout.contains(
            "  wl/wl.test.lsc:13: Fail: two\n      lines\n  rerun: lsc test wl --name 'wl fails'\n"
        ),
        "the failure: {all}"
    );
    assert!(all.contains("SKIP wl skips: no host\n"), "the skip: {all}");
    assert!(all.contains("1 passed, 1 failed, 1 skipped"), "the counts: {all}");
    let one = lsc(&dir, "test", &["wl", "--name", "wl passes"]);
    let one_all = text(&one.stdout) + &text(&one.stderr);
    assert_eq!(one.status.code(), Some(0), "{one_all}");
}

/// Code a person writes in a test file is still held to the import rule
/// (docs/p0-modules.md, Modules errors item 6): a local that takes an
/// import's name in an `it` body, in a `describe`'s setup or in a plain
/// `fn` of the file is refused, as in any other file. Only the functions
/// the test build writes itself, from line 2^30 on, may.
#[test]
fn a_test_files_own_code_may_not_bind_an_imported_name() {
    let cases = [
        (
            "it",
            "import util.{shown}\n\ndescribe \"c\":\n  it \"binds\":\n    shown = 1\n    _ = shown\n",
            "c/c.test.lsc:5:5: error: `shown` names both a local in",
        ),
        (
            "setup",
            "import util.{shown}\n\ndescribe \"c\":\n  shown = 1\n  it \"reads\":\n    _ = shown\n",
            "c/c.test.lsc:4:3: error: `shown` names both a local in",
        ),
        (
            "fn",
            "import util.{shown}\n\nfn twice() -> int:\n  shown = 2\n  shown\n\ndescribe \"c\":\n  it \"calls\":\n    _ = twice()\n",
            "c/c.test.lsc:4:3: error: `shown` names both a local in `twice`",
        ),
    ];
    for (name, test, want) in cases {
        let dir = fresh(&format!("own-code-{name}"));
        write(&dir, "c/util/util.lsc", "pub fn shown() -> int: 7\n");
        write(&dir, "c/c.test.lsc", test);
        let out = lsc(&dir, "test", &["c"]);
        let all = text(&out.stdout) + &text(&out.stderr);
        assert_ne!(out.status.code(), Some(0), "{name}: {all}");
        assert!(all.contains(want), "{name}: {all}");
        assert!(all.contains("and an import of this file: rename the local"), "{name}: {all}");
    }
}

#[test]
fn each_it_runs_with_fresh_setup_and_a_failure_prints_one_block() {
    let dir = fresh("blocks");
    counter(&dir);
    let out = lsc(&dir, "test", &["counter"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    // Each test runs the setup above it afresh: "counts up" sees one bump.
    assert!(
        stdout.contains(
            "FAIL counter/counter.test.lsc:14 Counter counts up\n  counter/counter.test.lsc:16: expected 2, actual 1\n  rerun: lsc test counter --name 'Counter counts up'\n"
        ),
        "{stdout}"
    );
    // An error with no place shows at its test's `it` line.
    assert!(
        stdout.contains(
            "FAIL counter/counter.test.lsc:22 Counter when bumped twice passes up other errors\n  counter/counter.test.lsc:22: Other: boom\n"
        ),
        "{stdout}"
    );
    // A pass prints nothing; the last line counts tests, not builds.
    assert!(!stdout.contains("starts at zero"), "{stdout}");
    assert!(!stdout.contains("stands alone"), "{stdout}");
    assert!(stdout.trim_end().lines().last().unwrap().starts_with("3 passed, 2 failed ("), "{stdout}");
}

/// `lsc build --tests <dir>` writes the program that `lsc test` runs, so a
/// build system can build a folder's tests as one action and run it
/// (Bazel's `lsc_test`); `lsc check --tests` checks it.
#[test]
fn build_tests_writes_the_program_that_runs_the_tests() {
    let dir = fresh("build-tests");
    counter(&dir);
    let bin = dir.join("counter-tests").to_string_lossy().into_owned();
    // A test build is a dev build, as `lsc test` builds it: no `--dev`.
    let out = lsc(&dir, "build", &["--tests", "counter", "-o", &bin]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let run = Command::new(&bin).current_dir(dir.join("tree")).output().unwrap();
    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("FAIL counter/counter.test.lsc:14 Counter counts up\n"), "{stderr}");
    assert!(stderr.ends_with("3 passed, 2 failed\n"), "{stderr}");
    let run = Command::new(&bin).args(["--name", "Counter starts at zero"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(text(&run.stderr), "");
    let out = lsc(&dir, "check", &["counter", "--tests"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = lsc(&dir, "check", &["--lib", "--tests", "counter"]);
    assert!(text(&out.stderr).contains("give one of them"), "{}", text(&out.stderr));
    // Without the flag the folder leaves its tests out, and has no `main`.
    let out = lsc(&dir, "build", &["--dev", "counter", "-o", &bin]);
    assert!(!out.status.success(), "{}", text(&out.stdout));
    let out = lsc(&dir, "build", &["--tests", "--tests", "counter"]);
    assert!(text(&out.stderr).contains("`--tests` is given twice"), "{}", text(&out.stderr));
}

#[test]
fn list_prints_each_test_with_its_place_and_name() {
    let dir = fresh("list");
    counter(&dir);
    let out = lsc(&dir, "test", &["--list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "counter/counter.test.lsc:11 Counter starts at zero
counter/counter.test.lsc:14 Counter counts up
counter/counter.test.lsc:21 Counter when bumped twice is two
counter/counter.test.lsc:22 Counter when bumped twice passes up other errors
counter/counter.test.lsc:25 stands alone
"
    );
}

#[test]
fn name_and_file_line_pick_the_tests_to_run() {
    let dir = fresh("pick");
    counter(&dir);
    let out = lsc(&dir, "test", &["--name", "Counter starts at zero"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("\n1 passed, 0 failed ("), "{stdout}");
    // A line picks the innermost block that holds it, as RSpec does.
    let out = lsc(&dir, "test", &["--list", "counter/counter.test.lsc:19"]);
    assert_eq!(
        text(&out.stdout),
        "counter/counter.test.lsc:21 Counter when bumped twice is two
counter/counter.test.lsc:22 Counter when bumped twice passes up other errors
"
    );
    let out = lsc(&dir, "test", &["counter/counter.test.lsc:12"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("\n1 passed, 0 failed ("), "{stdout}");
    // `--filter` matches test names too.
    let out = lsc(&dir, "test", &["--list", "--filter", "bumped"]);
    assert_eq!(text(&out.stdout).lines().count(), 2, "{}", text(&out.stdout));
    // A name that no test has is an error.
    let out = lsc(&dir, "test", &["--name", "Counter flies"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("no test is named `Counter flies`"), "{}", text(&out.stderr));
}

#[test]
fn the_rerun_line_runs_the_failed_test_alone() {
    let dir = fresh("rerun");
    counter(&dir);
    let out = lsc(&dir, "test", &["counter"]);
    let stdout = text(&out.stdout);
    let rerun = stdout
        .lines()
        .find_map(|line| line.strip_prefix("  rerun: lsc test "))
        .unwrap_or_else(|| panic!("{stdout}"))
        .to_string();
    let shell = Command::new("sh")
        .arg("-c")
        .arg(format!("\"$LSC\" test {rerun}"))
        .env("LSC", lsc_test_compiler::path())
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let again = text(&shell.stdout);
    assert_eq!(shell.status.code(), Some(1), "{again}");
    assert!(again.contains("FAIL counter/counter.test.lsc:14 Counter counts up\n"), "{again}");
    assert!(again.contains("\n0 passed, 1 failed ("), "{again}");
}

#[test]
fn other_builds_leave_the_test_files_out() {
    let dir = fresh("left-out");
    write(&dir, "app/main.lsc", "fn main[log]():\n  _ <= log.out(\"app\")\n");
    // Not even parsed by `lsc run`: it would not build.
    write(&dir, "app/main.test.lsc", "it \"is broken\":\n  missing()!\n");
    let out = lsc(&dir, "run", &["app"]);
    assert_eq!(text(&out.stdout), "app\n", "{}", text(&out.stderr));
    let out = lsc(&dir, "check", &["app"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // `lsc test` builds it, with the folder's own `main` set aside.
    let out = lsc(&dir, "test", &["app"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("app/main.test.lsc:2"), "{stdout}");
    assert!(stdout.contains("missing"), "{stdout}");
}

#[test]
fn a_test_passes_up_any_error_and_names_its_capabilities() {
    let dir = fresh("errors");
    write(&dir, "io/data.txt", "41\n");
    write(
        &dir,
        "io/io.test.lsc",
        "describe \"reading\" [fs.read]:
  it \"parses the number\":
    text <= fs.readTextStrict(\"io/data.txt\")!
    n = int.parse(text.trim())!
    if n != 41: return null
    int.parse(\"x\")!
",
    );
    let out = lsc(&dir, "test", &["io"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("FAIL io/io.test.lsc:2 reading parses the number\n"), "{stdout}");
    assert!(stdout.contains("  io/io.test.lsc:2: ParseError: "), "{stdout}");
}

#[test]
fn the_rules_of_test_files_are_errors() {
    let cases = [
        (
            "plain.lsc",
            "describe \"x\":\n  it \"y\":\n    pass\n",
            "a `describe` or `it` block goes in a test file: rename `plain.lsc` to `plain.test.lsc`",
        ),
        ("m.test.lsc", "fn main():\n  pass\n\nit \"y\":\n  pass\n", "a test file has no `fn main`"),
        (
            "s.test.lsc",
            "describe \"x\":\n  it \"y\":\n    pass\n  z = 1\n",
            "a `describe` block's setup goes above its first `it` or `describe`",
        ),
        ("d.test.lsc", "it \"y\":\n  pass\nit \"y\":\n  pass\n", "two tests of this folder are named `y`"),
        ("e.test.lsc", "it \"\":\n  pass\n", "`it` needs a name that says what it tests"),
        (
            "f.test.lsc",
            "describe \"x\":\n  fn helper() -> int: 1\n  it \"y\":\n    pass\n",
            "declare this at the top level of the file",
        ),
    ];
    for (file, source, message) in cases {
        let dir = fresh("rules");
        write(&dir, &format!("t/{file}"), source);
        let out = lsc(&dir, "check", &[&format!("t/{file}")]);
        let out = if out.status.success() { lsc(&dir, "test", &["t"]) } else { out };
        let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
        assert!(all.contains(message), "{file}: {all}");
    }
    // Anywhere else `describe` and `it` are ordinary names.
    let dir = fresh("names");
    write(&dir, "ok.lsc", "fn it(x: str) -> str:\n  x\n\nfn main[log]():\n  _ <= log.out(it(\"a\"))\n");
    let out = lsc(&dir, "run", &["ok.lsc"]);
    assert_eq!(text(&out.stdout), "a\n", "{}", text(&out.stderr));
}

/// A `test_*.lsc` file with `it` blocks is not passed over: its build says
/// to rename it to a test file.
#[test]
fn a_test_program_name_with_test_blocks_says_to_rename_it() {
    let dir = fresh("misnamed");
    write(&dir, "pkg/test_sum.lsc", "it \"adds\":\n  pass\n");
    let out = lsc(&dir, "test", &["pkg"]);
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("rename `test_sum.lsc` to `sum.test.lsc`"), "{all}");
    // One that does not parse is a test too, whose build says why.
    write(&dir, "pkg/test_sum.lsc", "it \"adds\":\n  pass\n  )\n");
    let out = lsc(&dir, "test", &["pkg"]);
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("test_sum.lsc:3"), "{all}");
}

/// foundry's `tools/*.test.lsc` are programs, each with a `fn main` and no
/// test block, that `lsc run` runs by name. They still run so, and `lsc
/// test` does not take their folder for a test build.
#[test]
fn a_program_named_like_a_test_file_still_runs_by_name() {
    let dir = fresh("program");
    write(&dir, "tools/alarm.lsc", "fn main[log]():\n  _ <= log.out(\"alarm\")\n");
    write(&dir, "tools/alarm.test.lsc", "fn main[log]():\n  _ <= log.out(\"alarm checked\")\n");
    let out = lsc(&dir, "run", &["tools/alarm.test.lsc"]);
    assert_eq!(text(&out.stdout), "alarm checked\n", "{}", text(&out.stderr));
    let out = lsc(&dir, "run", &["tools/alarm.lsc"]);
    assert_eq!(text(&out.stdout), "alarm\n", "{}", text(&out.stderr));
    let out = lsc(&dir, "test", &["--list", "tools"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(text(&out.stderr).contains("no tests under `tools`"), "{}", text(&out.stderr));
    let out = lsc(&dir, "test", &["tools/alarm.test.lsc"]);
    assert_eq!(out.status.code(), Some(0), "{}\n{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stdout).starts_with("PASS tools/alarm.test.lsc ("), "{}", text(&out.stdout));
}

/// A `tests` folder that is a test program keeps running as one when a
/// test file joins it, and its test file runs as a test build beside it.
#[test]
fn a_test_file_beside_a_test_program_leaves_the_program_running() {
    let dir = fresh("beside");
    write(&dir, "pkg/tests/main.lsc", "fn main[log]():\n  _ <= log.out(\"program ran\")\n");
    write(&dir, "pkg/tests/helper.lsc", "fn helper() -> int: 1\n");
    write(&dir, "pkg/tests/x.test.lsc", "it \"helps\":\n  if helper() != 1: return null\n");
    let out = lsc(&dir, "test", &["--verbose", "pkg"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("program ran"), "{stdout}");
    assert!(stdout.trim_end().lines().last().unwrap().starts_with("2 passed, 0 failed ("), "{stdout}");
}

/// The folder's own `main`, set aside in a test build, keeps the rule that
/// a nullable `main` may end on a statement.
#[test]
fn a_folder_main_that_ends_on_a_statement_still_builds_with_tests() {
    let dir = fresh("folder-main");
    write(
        &dir,
        "app/main.lsc",
        "error struct Bad:\n  message: str\n\nfn check(n: int) -> null | Bad:\n  if n > 1: return Bad(message: \"big\")\n  null\n\nfn main[log]() -> null | Bad:\n  check(1)!\n  _ <= log.out(\"ok\")\n",
    );
    write(&dir, "app/main.test.lsc", "it \"checks one\":\n  check(1)!\n");
    let out = lsc(&dir, "test", &["app"]);
    assert_eq!(out.status.code(), Some(0), "{}\n{}", text(&out.stdout), text(&out.stderr));
}

/// The rerun line quotes a folder that the shell would split, and naming a
/// test file with no `it` is an error.
#[test]
fn the_rerun_line_quotes_the_folder_and_an_empty_pick_is_an_error() {
    let dir = fresh("quoted");
    write(
        &dir,
        "my app/a.test.lsc",
        "import lsc/testing.{expectEqual}\n\nit \"adds\":\n  expectEqual(1 + 1, 3)!\n",
    );
    write(&dir, "my app/b.test.lsc", "fn helper() -> int: 1\n");
    let out = lsc(&dir, "test", &["my app"]);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("  rerun: lsc test 'my app' --name 'adds'\n"), "{stdout}");
    let out = lsc(&dir, "test", &["my app/b.test.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("`my app/b.test.lsc` has no `it` block"), "{}", text(&out.stderr));
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

#[test]
fn node_runs_the_same_tests_with_the_same_blocks() {
    if !node_available() {
        return;
    }
    let dir = fresh("node");
    counter(&dir);
    let out = lsc(&dir, "test", &["--target", "node", "counter"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    assert!(
        stdout.contains(
            "FAIL counter/counter.test.lsc:14 Counter counts up\n  counter/counter.test.lsc:16: expected 2, actual 1\n  rerun: lsc test counter --name 'Counter counts up'\n"
        ),
        "{stdout}"
    );
    assert!(stdout.trim_end().lines().last().unwrap().starts_with("3 passed, 2 failed ("), "{stdout}");
    // `lsc build --target node --tests` writes the same program, a program
    // as `--main` writes one.
    let js = dir.join("counter-tests").to_string_lossy().into_owned();
    let out = lsc(&dir, "build", &["--target", "node", "--tests", "counter", "-o", &js]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let run = Command::new("node").arg(format!("{js}.mjs")).current_dir(dir.join("tree")).output().unwrap();
    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    assert!(text(&run.stderr).ends_with("3 passed, 2 failed\n"), "{}", text(&run.stderr));
}

/// A test program's `# lsc runs:` line (or `// lsc runs:`) names a program
/// it starts with `lsc run`: lsc test builds and keeps that program in the
/// run cache before the test's clock starts (compiler/lsc2/tester.lsc,
/// `prebuildTools`, with run.lsc's `LSC_RUN_BUILD_ONLY`) and starts
/// nothing of it, so a later `lsc run` of it is a hit. A named program
/// that doesn't build fails the test by name, before it runs. Harm:
/// test_scriptgate's `lsc run` of langcheck built cold inside its own
/// 240 s limit and timed out on loaded CI hosts.
#[test]
fn a_test_programs_declared_lsc_run_is_built_before_its_clock() {
    let dir = fresh("declared-runs");
    // Each program leaves a marker when it runs, so a start shows.
    let marking = |name: &str| format!("fn main[fs]():\n  _ <= fs.writeText(\"{name}.ran\", \"ran\")\n");
    write(&dir, "tools/hello.lsc", &marking("hello"));
    write(&dir, "tools/old.lsc", &marking("old"));
    write(
        &dir,
        "tools/test_uses.lsc",
        "# lsc runs: hello.lsc\n// lsc runs: old.lsc\n\nfn main[log]():\n  _ <= log.out(\"ok\")\n",
    );
    let tested = lsc(&dir, "test", &["tools/test_uses.lsc"]);
    // From a folder below, `../` names the same program: it is built as
    // `tools/up.lsc`, the spelling the run below uses.
    write(&dir, "tools/up.lsc", &marking("up"));
    write(
        &dir,
        "tools/sub/test_up.lsc",
        "// lsc runs: ../up.lsc\n\nfn main[log]():\n  _ <= log.out(\"ok\")\n",
    );
    let up = lsc(&dir, "test", &["tools/sub/test_up.lsc"]);
    assert!(up.status.success(), "{}{}", text(&up.stdout), text(&up.stderr));
    assert!(tested.status.success(), "{}{}", text(&tested.stdout), text(&tested.stderr));
    let tree = dir.join("tree");
    for name in ["hello", "old", "up"] {
        assert!(!tree.join(format!("{name}.ran")).exists(), "the pre-build started {name}");
        // Built and kept: the run is a hit, and this time it runs.
        let ran = Command::new(lsc_test_compiler::path())
            .args(["run", &format!("tools/{name}.lsc")])
            .current_dir(&tree)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_RUN_CACHE_LOG", "1")
            .env_remove("LSC_RUN_CACHE")
            .output()
            .unwrap();
        assert!(ran.status.success(), "{name}: {}", text(&ran.stderr));
        assert!(text(&ran.stderr).contains("lsc run: cache hit"), "{name}: {}", text(&ran.stderr));
        assert!(tree.join(format!("{name}.ran")).exists(), "{name} did not run");
    }

    write(&dir, "tools/broken.lsc", "fn main[log]():\n  _ <= log.out(nope)\n");
    write(
        &dir,
        "tools/test_broken.lsc",
        "# lsc runs: broken.lsc\n\nfn main[log]():\n  _ <= log.out(\"ok\")\n",
    );
    let failed = lsc(&dir, "test", &["tools/test_broken.lsc"]);
    let said = format!("{}{}", text(&failed.stdout), text(&failed.stderr));
    assert!(!failed.status.success(), "{said}");
    assert!(said.contains("a program it runs does not build"), "{said}");
    assert!(said.contains("tools/broken.lsc"), "{said}");
}

/// `LSC_RUN_BUILD_ONLY=1 lsc run` builds and starts nothing (compiler/lsc2/
/// run.lsc, `runBuildOnly`): on a miss, which keeps the program; on a hit;
/// and with the run cache off, which keeps nothing. Each exits 0, and the
/// program's marker never appears.
#[test]
fn lsc_run_build_only_starts_nothing() {
    let dir = fresh("build-only");
    write(&dir, "tools/mark.lsc", "fn main[fs]():\n  _ <= fs.writeText(\"mark.ran\", \"ran\")\n");
    let tree = dir.join("tree");
    for (step, cache, logged) in
        [("miss", None, "cache miss"), ("hit", None, "cache hit"), ("cache off", Some("off"), "")]
    {
        let mut command = Command::new(lsc_test_compiler::path());
        command
            .args(["run", "tools/mark.lsc"])
            .current_dir(&tree)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_RUN_CACHE_LOG", "1")
            .env("LSC_RUN_BUILD_ONLY", "1");
        match cache {
            Some(mode) => command.env("LSC_RUN_CACHE", mode),
            None => command.env_remove("LSC_RUN_CACHE"),
        };
        let ran = command.output().unwrap();
        assert!(ran.status.success(), "{step}: {}", text(&ran.stderr));
        assert_eq!(text(&ran.stdout), "", "{step}");
        if !logged.is_empty() {
            assert!(
                text(&ran.stderr).contains(&format!("lsc run: {logged}")),
                "{step}: {}",
                text(&ran.stderr)
            );
        }
        assert!(!tree.join("mark.ran").exists(), "{step}: the program started");
    }
}

/// A test program that starts `lsc run` (a list that opens
/// `["run", <program>, "--"`, compiler/lsc2/tester.lsc `startsLscRun`) and
/// names no program on a `# lsc runs:` line gets one warning line from lsc
/// test, and passes as before; one that names its program gets none, and
/// so does one that writes `# lsc runs: -` (it runs only programs it
/// writes), and one whose `"run"` is only data: no `--` anywhere, a list
/// that ends at its first item, `["run", "--"]` or the shape in a comment.
/// A program item that is a call still warns, and so does a run through
/// `/usr/bin/env` (the list after its "/usr/bin/env" argument, as `args:`
/// or by position, opening `["lsc", "run", <program>, "--"`), but not
/// those words as data or as another call's `args:`, nor a list written one
/// item to a line (in this repo mostly an expected argv). A run with flags before its program (`--dep`, `--stamp`, which
/// its run key holds, so no pre-build helps it) does not warn.
#[test]
fn an_undeclared_lsc_run_in_a_test_is_warned_about() {
    let dir = fresh("undeclared-run");
    write(&dir, "tools/hello.lsc", "fn main[log]():\n  _ <= log.out(\"hi\")\n");
    let body = "fn words() -> List<str>:\n  [\"run\", \"hello.lsc\", \"--\", \"x\"]\n\nfn main[log]():\n  _ <= log.out(words().join(\" \"))\n";
    write(&dir, "tools/test_plain.lsc", body);
    write(&dir, "tools/test_named.lsc", &format!("# lsc runs: hello.lsc\n\n{body}"));
    let warning = "starts `lsc run` but has no `# lsc runs: <path>` line";
    let plain = lsc(&dir, "test", &["tools/test_plain.lsc"]);
    let said = format!("{}{}", text(&plain.stdout), text(&plain.stderr));
    assert!(plain.status.success(), "{said}");
    assert_eq!(said.matches(warning).count(), 1, "{said}");
    assert!(said.contains("tools/test_plain.lsc"), "{said}");
    let named = lsc(&dir, "test", &["tools/test_named.lsc"]);
    let said = format!("{}{}", text(&named.stdout), text(&named.stderr));
    assert!(named.status.success(), "{said}");
    assert!(!said.contains(warning), "{said}");
    let data = "fn step() -> List<str>:\n  [\"lsc\", \"run\", \"bazel/ci.lsc\"]\n\nfn main[log]():\n  _ <= log.out(step().join(\" \"))\n";
    write(&dir, "tools/test_data.lsc", data);
    // Past the text check (each holds "run" and "--"), the lexer's reading:
    // a `"run"` list that ends at its first item, `["run", "--"]` with no
    // program, and the shape in a comment start nothing; a program item
    // that is a call is still the program.
    let mixed = "// [\"run\", \"hello.lsc\", \"--\"]\nfn words() -> List<List<str>>:\n  [[\"run\", \"-h\"], [\"x\", \"--\", \"y\"], [\"run\", \"--\"]]\n\nfn main[log]():\n  _ <= log.out(words().length().text())\n";
    write(&dir, "tools/test_mixed.lsc", mixed);
    let nested = "fn named(x: str) -> str:\n  x\n\nfn words() -> List<str>:\n  [\"run\", named(\"hello.lsc\"), \"--\"]\n\nfn main[log]():\n  _ <= log.out(words().join(\" \"))\n";
    write(&dir, "tools/test_nested.lsc", nested);
    let mixed_run = lsc(&dir, "test", &["tools/test_mixed.lsc"]);
    let said = format!("{}{}", text(&mixed_run.stdout), text(&mixed_run.stderr));
    assert!(mixed_run.status.success(), "{said}");
    assert!(!said.contains(warning), "{said}");
    let nested_run = lsc(&dir, "test", &["tools/test_nested.lsc"]);
    let said = format!("{}{}", text(&nested_run.stdout), text(&nested_run.stderr));
    assert!(nested_run.status.success(), "{said}");
    assert_eq!(said.matches(warning).count(), 1, "{said}");
    // Through /usr/bin/env, the list after the "/usr/bin/env" argument
    // warns, given as `args:` or by position, after a comma or on the next
    // line; the same words as data, as another call's `args:`, or one item
    // to a line, don't.
    let spawn = "fn spawn(cmd: str, args: List<str>) -> int:\n  args.length() + cmd.length()\n\nfn main[log]():\n  _ <= log.out(n().text())\n\nfn n() -> int:\n  ";
    let list = "[\"lsc\", \"run\", \"hello.lsc\", \"--\", \"x\"]";
    let cases = [
        ("test_env_args.lsc", format!("{spawn}spawn(\"/usr/bin/env\", args: {list})\n"), 1),
        ("test_env_args_line.lsc", format!("{spawn}spawn(\n    \"/usr/bin/env\"\n    args: {list}\n  )\n"), 1),
        ("test_env_pos.lsc", format!("{spawn}spawn(\"/usr/bin/env\", {list})\n"), 1),
        ("test_env_pos_line.lsc", format!("{spawn}spawn(\n    \"/usr/bin/env\"\n    {list}\n  )\n"), 1),
        ("test_other_args.lsc", format!("{spawn}spawn(\"lsc\", args: {list})\n"), 0),
        ("test_env_data.lsc", format!("fn words() -> List<str>:\n  {list}\n\nfn main[log]():\n  _ <= log.out(words().join(\" \"))\n"), 0),
        ("test_lines.lsc", "fn words() -> List<str>:\n  [\n    \"run\"\n    \"hello.lsc\"\n    \"--\"\n  ]\n\nfn main[log]():\n  _ <= log.out(words().join(\" \"))\n".to_string(), 0),
    ];
    for (name, source, warns) in cases {
        let file = format!("tools/{name}");
        write(&dir, &file, &source);
        let ran = lsc(&dir, "test", &[file.as_str()]);
        let said = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
        assert!(ran.status.success(), "{file}: {said}");
        assert_eq!(said.matches(warning).count(), warns, "{file}: {said}");
    }
    let flagged = "fn words() -> List<List<str>>:\n  [[\"run\", \"--dep=x=y\", \"hello.lsc\", \"--\"], [\"run\", \"--stamp\", \"hello.lsc\", \"--\"]]\n\nfn main[log]():\n  _ <= log.out(words().length().text())\n";
    write(&dir, "tools/test_flagged.lsc", flagged);
    let flagged_run = lsc(&dir, "test", &["tools/test_flagged.lsc"]);
    let said = format!("{}{}", text(&flagged_run.stdout), text(&flagged_run.stderr));
    assert!(flagged_run.status.success(), "{said}");
    assert!(!said.contains(warning), "{said}");
    write(&dir, "tools/test_own.lsc", &format!("# lsc runs: -\n\n{body}"));
    let own = lsc(&dir, "test", &["tools/test_own.lsc"]);
    let said = format!("{}{}", text(&own.stdout), text(&own.stderr));
    assert!(own.status.success(), "{said}");
    assert!(!said.contains(warning), "{said}");
    let quiet = lsc(&dir, "test", &["tools/test_data.lsc"]);
    let said = format!("{}{}", text(&quiet.stdout), text(&quiet.stderr));
    assert!(quiet.status.success(), "{said}");
    assert!(!said.contains(warning), "{said}");
}
