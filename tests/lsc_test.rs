//! `lsc test` (stdlib roadmap S1-26; `lsc doc testing`): it finds the test
//! programs under the folders it is given, builds each one for dev through
//! the `lsc run` cache, runs them in parallel with a deadline each, prints
//! a failed test's output, ends with `N passed, M failed`, and exits 1 when
//! any test failed. tests/node_lsc_test.rs runs the same tree on node.

#[path = "support/cgroup_probe.rs"]
mod cgroup_probe;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh folder for one test, under this test binary's temporary
/// directory, with its own cache home beside it. It is removed when the
/// test ends, so no tree of tests that fail on purpose is left behind.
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
        .join("lsc_test")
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

/// `lsc test <args>` in `dir/tree`, with `dir/cache` as its cache home.
fn lsc_test(dir: &Path, args: &[&str]) -> Output {
    lsc_in(dir, "test", args)
}

fn lsc_in(dir: &Path, command: &str, args: &[&str]) -> Output {
    lsc_in_with(dir, command, args, &[])
}

/// `lsc_in` with `extra` (name, value) set in lsc's environment too.
fn lsc_in_with(dir: &Path, command: &str, args: &[&str], extra: &[(&str, &str)]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg(command)
        .args(args)
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        // lsc's own limits, not one our CI's test parts pass on: the cache
        // tests here count on what a build keeps.
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
        .env_remove("LSC_TEST_CONTAIN")
        .envs(extra.iter().copied())
        .output()
        .unwrap()
}

const PASS: &str = "fn main():\n  print(\"hello from a passing test\")\n";

const FAIL: &str = "error struct TestFailure:
  message: str

fn expect(ok: bool, message: str) -> null | TestFailure:
  if not ok: return TestFailure(message: message)
  null

fn main[log]() -> null | TestFailure:
  log(\"checking\")
  expect(1 + 1 == 3, \"one and one make three\")!
";

const EXIT_3: &str = "fn main() -> int in 0..255:\n  print(\"exiting 3\")\n  3\n";

/// The tree most tests here use: two tests that pass, two that fail, and
/// files and folders that are not tests.
fn tree(dir: &Path) {
    write(dir, "test_pass.lsc", PASS);
    write(dir, "test_fail.lsc", FAIL);
    write(dir, "sub/deeper/test_exit.lsc", EXIT_3);
    // A package's `tests/` folder is one test, built from all its files.
    write(dir, "pkg/tests/main.lsc", "fn main():\n  print(helper())\n");
    write(dir, "pkg/tests/helper.lsc", "fn helper() -> str: \"helped\"\n");
    // Not tests: a module file named test_*, a program not named test_*,
    // and tests in a hidden folder, `vendor` and `node_modules`.
    write(dir, "lib/test_util.lsc", "fn util() -> int: 1\n");
    write(dir, "tool.lsc", PASS);
    write(dir, ".hidden/test_hidden.lsc", EXIT_3);
    write(dir, "vendor/test_vendored.lsc", EXIT_3);
    write(dir, "node_modules/test_module.lsc", EXIT_3);
}

#[test]
fn it_finds_the_tests_and_lists_them_in_order() {
    let dir = fresh("list");
    tree(&dir);
    let out = lsc_test(&dir, &["--list"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "pkg/tests\nsub/deeper/test_exit.lsc\ntest_fail.lsc\ntest_pass.lsc\n");
    // A folder and a file named on the command line; a file is a test
    // whatever its name, and a test named twice runs once.
    let out = lsc_test(&dir, &["--list", "sub", "tool.lsc", "sub/deeper/test_exit.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "sub/deeper/test_exit.lsc\ntool.lsc\n");
    let out = lsc_test(&dir, &["--list", "--filter", "pass"]);
    assert_eq!(text(&out.stdout), "test_pass.lsc\n");
}

#[test]
fn it_runs_every_test_and_prints_only_the_failures_output() {
    let dir = fresh("run");
    tree(&dir);
    let out = lsc_test(&dir, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    for line in [
        "PASS test_pass.lsc (",
        "PASS pkg/tests (",
        "FAIL test_fail.lsc (exit 1, ",
        "FAIL sub/deeper/test_exit.lsc (exit 3, ",
    ] {
        assert_eq!(stdout.lines().filter(|l| l.starts_with(line)).count(), 1, "{line}: {stdout}");
    }
    // A failed test's output, in order, under its header; a passing
    // test's output is not printed.
    let at = stdout.find("--- FAIL test_fail.lsc (exit 1").expect(&stdout);
    assert!(stdout[at..].contains("\nchecking\nTestFailure: one and one make three\n"), "{stdout}");
    assert!(stdout.contains("--- FAIL sub/deeper/test_exit.lsc (exit 3, "), "{stdout}");
    assert!(stdout.contains("\nexiting 3\n"), "{stdout}");
    assert!(!stdout.contains("hello from a passing test"), "{stdout}");
    assert!(!stdout.contains("helped"), "{stdout}");
    let last = stdout.lines().last().unwrap();
    assert!(last.starts_with("2 passed, 2 failed ("), "{stdout}");
    // `--verbose` prints every test's output; the passing ones alone exit 0.
    let out = lsc_test(&dir, &["--verbose", "test_pass.lsc", "pkg"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("--- PASS test_pass.lsc ("), "{stdout}");
    assert!(stdout.contains("\nhello from a passing test\n"), "{stdout}");
    assert!(stdout.contains("\nhelped\n"), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("2 passed, 0 failed ("), "{stdout}");
}

/// Standard output and error share one pipe, so their lines keep their
/// order.
#[test]
fn output_and_error_lines_keep_their_order() {
    let dir = fresh("order");
    write(
        &dir,
        "test_order.lsc",
        "fn main[log, log.stderr]() -> int in 0..255:\n  log(\"one\")\n  log.error(\"two\")\n  log(\"three\")\n  1\n",
    );
    let out = lsc_test(&dir, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("\none\ntwo\nthree\n"), "{stdout}");
}

/// A test that does not compile fails, with the error and the reference
/// topic `lsc run` would name, and the other tests still run.
#[test]
fn a_test_that_does_not_build_fails_with_its_error() {
    let dir = fresh("build");
    write(&dir, "test_pass.lsc", PASS);
    write(&dir, "test_bad.lsc", "fn main():\n  x: int = \"s\"\n");
    write(&dir, "test_names.lsc", "import missing\n\nfn main(): pass\n");
    let out = lsc_test(&dir, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("FAIL test_bad.lsc (does not build)"), "{stdout}");
    assert!(
        stdout.contains("test_bad.lsc:2:12: error: expected `int`, found `str`\nthe language reference"),
        "{stdout}"
    );
    assert!(stdout.contains("FAIL test_names.lsc (does not build)"), "{stdout}");
    assert!(stdout.contains("names no module"), "{stdout}");
    assert!(stdout.contains("PASS test_pass.lsc ("), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("1 passed, 2 failed ("), "{stdout}");
}

/// A program test's build goes through the `lsc run` cache under `lsc run
/// --dev`'s key: a second `lsc test` builds nothing, `lsc run --dev` of one
/// hits the entry `lsc test` made, and `lsc test` of a program `lsc run
/// --dev` built first builds nothing.
#[test]
fn builds_share_the_run_cache_with_lsc_run_dev() {
    let dir = fresh("cache");
    write(&dir, "test_pass.lsc", PASS);
    write(&dir, "test_exit.lsc", EXIT_3);
    let first = text(&lsc_test(&dir, &[]).stdout);
    let built =
        |out: &str| out.lines().filter(|l| !l.starts_with("---") && l.contains(", built in ")).count();
    assert_eq!(built(&first), 2, "{first}");
    let second = text(&lsc_test(&dir, &["--jobs", "1", "--timeout", "1h"]).stdout);
    assert!(!second.contains("built in"), "{second}");
    assert!(second.contains("PASS test_pass.lsc ("), "{second}");
    let run = Command::new(lsc_test_compiler::path())
        .args(["run", "--dev", "test_pass.lsc"])
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env_remove("LSC_RUN_CACHE")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(text(&run.stderr), "lsc run: cache hit\n");
    assert_eq!(text(&run.stdout), "hello from a passing test\n");
    // Run, then test: `lsc run --dev` of a new program makes the entry,
    // and `lsc test` of it builds nothing.
    write(&dir, "test_later.lsc", "fn main():\n  print(\"run first\")\n");
    let run = Command::new(lsc_test_compiler::path())
        .args(["run", "--dev", "test_later.lsc"])
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env_remove("LSC_RUN_CACHE")
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(text(&run.stderr).contains("lsc run: cache miss\n"), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "run first\n");
    let tested = text(&lsc_test(&dir, &["test_later.lsc"]).stdout);
    assert!(tested.contains("PASS test_later.lsc (") && !tested.contains("built in"), "{tested}");
    // With the cache off, each test still builds and runs.
    let off = Command::new(lsc_test_compiler::path())
        .args(["test", "test_pass.lsc"])
        .current_dir(dir.join("tree"))
        .env("LSC_RUN_CACHE", "off")
        .output()
        .unwrap();
    let stdout = text(&off.stdout);
    assert!(off.status.success(), "{stdout}{}", text(&off.stderr));
    assert!(stdout.contains("PASS test_pass.lsc (") && stdout.contains("built in"), "{stdout}");
}

/// The process id a test's helper wrote to `file`, waiting for the file
/// as long as a loaded machine may take to start the helper.
fn pid_in(dir: &Path, file: &str) -> String {
    let path = dir.join("tree").join(file);
    let start = Instant::now();
    while !path.exists() && start.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).trim().to_string()
}

/// Whether process `pid` is gone, waiting up to 30 s for it to be reaped.
fn gone(pid: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        let alive = Command::new("/bin/kill").args(["-0", pid]).output().is_ok_and(|o| o.status.success());
        if !alive {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Whether the in-group child that writes `file` is gone, once `lsc test`
/// has returned: lsc has killed the test's whole group by then, so a file
/// not there yet never comes, and its child counts as gone; a file that is
/// there names a process that must end (`gone`). For a child outside the
/// group, which lives on, use `pid_in`.
fn gone_if_started(dir: &Path, file: &str) -> bool {
    match std::fs::read_to_string(dir.join("tree").join(file)) {
        Ok(pid) => gone(pid.trim()),
        Err(_) => true,
    }
}

/// A shell that writes its pid to `<name>.pid`, all at once, then becomes
/// a 600 s sleep: long past any build, so that only lsc can have ended it.
fn helper(name: &str) -> String {
    format!("echo $$ > {name}.tmp; mv {name}.tmp {name}.pid; exec /bin/sleep 600")
}

/// `helper`, which prints `line` once its pid file is in place. A test
/// that reads a line its child printed first, and then ends, can be killed
/// with the child before the child writes the file: in main CI at
/// e48c4a0c (Nov 6), `leave.pid` never came.
fn helper_saying(name: &str, line: &str) -> String {
    format!("echo $$ > {name}.tmp; mv {name}.tmp {name}.pid; echo {line}; exec /bin/sleep 600")
}

/// A test past its limit fails, and lsc kills its whole process group,
/// the processes it started included. A test that ends with a process
/// still running loses that process too. The limit starts once a test is
/// built, so however long the builds take, the hung test's line says
/// `timed out after 5000ms`. A child in the test's group may not have
/// written its pid file before the kill on a loaded host; since lsc has
/// killed the whole group by the time `lsc test` returns, such a file
/// never comes, and `gone_if_started` counts it gone. `test_late.lsc`'s
/// child sleeps 7 s, past the 5 s limit, before it writes its file, so
/// it always takes that path; 4 s after `lsc test` returns, past the time
/// a living child would have written it, the file is still not there,
/// which a child the kill missed would fail.
#[test]
fn the_deadline_kills_the_test_and_everything_it_started() {
    let dir = fresh("deadline");
    write(
        &dir,
        "test_hang.lsc",
        &format!(
            "fn main[proc, clock]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])
  child = p!
  print(\"waiting\")
  await clock.sleepMs(600000)
  now child.close()
",
            helper("hang")
        ),
    );
    write(
        &dir,
        "test_leave.lsc",
        &format!(
            "fn main[proc]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])
  child = p!
  line <= child.stdout.read(max: 64)
  if line is IoError: return line
  now child.close()
",
            helper_saying("leave", "ready")
        ),
    );
    write(
        &dir,
        "test_late.lsc",
        &format!(
            "fn main[proc, clock]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"/bin/sleep 7; {}\"])
  child = p!
  await clock.sleepMs(600000)
  now child.close()
",
            helper("late")
        ),
    );
    let out = lsc_test(&dir, &["--timeout", "5000ms"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(stdout.lines().any(|l| l.starts_with("FAIL test_hang.lsc (timed out after 5000ms")), "{stdout}");
    assert!(
        stdout.contains(
            "\nwaiting\n[lsc test: the test ran past its 5000ms limit, so lsc killed its process group;"
        ),
        "{stdout}"
    );
    assert!(stdout.lines().any(|l| l.starts_with("PASS test_leave.lsc (")), "{stdout}");
    assert!(stdout.lines().any(|l| l.starts_with("FAIL test_late.lsc (timed out after 5000ms")), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("1 passed, 2 failed ("), "{stdout}");
    assert!(gone_if_started(&dir, "hang.pid"), "the hung test's child still runs");
    // lsc test returns once test_late's 5 s limit has passed; the late child,
    // were it alive, would write its file at 7 s, about 2 s later.
    std::thread::sleep(Duration::from_secs(4));
    assert!(!dir.join("tree").join("late.pid").exists(), "the late child wrote its file after the kill");
    assert!(gone_if_started(&dir, "late.pid"), "the late child counts as gone");
    assert!(gone(&pid_in(&dir, "leave.pid")), "the child a passing test left still runs");
}

/// SIGTERM to lsc reaches every running test's process group, which a
/// terminal's signal would not, and then ends lsc by the same signal.
/// SIGINT and SIGHUP take the same path; they are not sent here, since a
/// shell may start a background job with them ignored, and lsc keeps a
/// signal it was started with ignored.
#[test]
fn a_stop_signal_reaches_the_running_tests_and_ends_lsc() {
    let dir = fresh("signal");
    write(
        &dir,
        "test_wait.lsc",
        &format!(
            "fn main[proc, clock]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])
  child = p!
  await clock.sleepMs(600000)
  now child.close()
",
            helper("wait")
        ),
    );
    let mut lsc = Command::new(lsc_test_compiler::path())
        .arg("test")
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The test runs once its child has written its pid; the build before
    // it can take minutes on a loaded machine.
    let pid_file = dir.join("tree/wait.pid");
    let start = Instant::now();
    while !pid_file.exists() {
        if lsc.try_wait().unwrap().is_some() {
            let out = lsc.wait_with_output().unwrap();
            panic!("lsc ended first: {}{}", text(&out.stdout), text(&out.stderr));
        }
        assert!(start.elapsed() < Duration::from_secs(600), "the test never started");
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid = pid_in(&dir, "wait.pid");
    let sent = Command::new("/bin/kill").args(["-TERM", &lsc.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let out = lsc.wait_with_output().unwrap();
    assert_eq!(out.status.signal(), Some(15), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert!(gone(&pid), "the test's child still runs");
}

/// A test's output keeps its first and its last 512 KB, with a line that
/// says how much it left out between them.
#[test]
fn a_flood_of_output_keeps_its_head_and_its_tail() {
    let dir = fresh("flood");
    let line = "x".repeat(99);
    write(
        &dir,
        "test_flood.lsc",
        &format!(
            "fn main() -> int in 0..255:\n  print(\"first\")\n  let i = 0\n  while i < 30000:\n    print(\"{line}\")\n    now i = i + 1\n  print(\"last\")\n  1\n"
        ),
    );
    let out = lsc_test(&dir, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let printed = format!("first\n{}last\n", format!("{line}\n").repeat(30000));
    let kept = 512 << 10;
    let expected = format!(
        "\n{}\n[lsc test: {} bytes of output left out here]\n{}\n0 passed, 1 failed (",
        &printed[..kept],
        printed.len() - 2 * kept,
        &printed[printed.len() - kept..]
    );
    assert!(stdout.contains("\n--- FAIL test_flood.lsc (exit 1, "), "{}", &stdout[..200.min(stdout.len())]);
    assert!(stdout.contains(&expected), "{} bytes: {}", stdout.len(), &stdout[..200.min(stdout.len())]);
}

/// Tests whose `main` returns an error with an `at` that is a byte offset,
/// not a place in the source: a `ParseError` and a `json.DecodeError`.
const NOT_A_PLACE: [&str; 2] = [
    "fn main() -> null | ParseError:\n  n = int.parse(\"12x\")!\n  print(n)\n",
    "import lsc/json\n\nstruct P:\n  xs: List<int>\n\nfn main() -> null | json.DecodeError:\n  p = json.decode<P>(\"{\\\"xs\\\": [1, 2, \\\"three\\\"]}\")!\n  print(p.xs.length())\n",
];

/// stdlib S1-27: a test whose `main` returned an error gets a second line
/// under its verdict: the error's `at` and message, as lsc/testing's
/// checks give them, or its name and message without an `at`. A test that
/// failed some other way gets none.
#[test]
fn a_failed_check_prints_its_place_and_message_under_its_verdict() {
    let dir = fresh("reported");
    write(
        &dir,
        "test_sum.lsc",
        "import lsc/testing\n\nfn main() -> null | testing.Failure:\n  testing.expect(1 < 2, \"ordered\")!\n  testing.expectEqual(2 + 2, 5)!\n",
    );
    write(&dir, "sub/test_plain.lsc", FAIL);
    write(&dir, "test_exit.lsc", EXIT_3);
    write(&dir, "test_parse.lsc", NOT_A_PLACE[0]);
    write(&dir, "test_json.lsc", NOT_A_PLACE[1]);
    let out = lsc_test(&dir, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    let after = |verdict: &str| {
        let lines: Vec<&str> = stdout.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with(verdict))
            .unwrap_or_else(|| panic!("{verdict}: {stdout}"));
        lines.get(at + 1).copied().unwrap_or("").to_string()
    };
    assert_eq!(after("FAIL test_sum.lsc (exit 1, "), "  test_sum.lsc:5: expected 5, actual 4", "{stdout}");
    assert_eq!(
        after("FAIL sub/test_plain.lsc (exit 1, "),
        "  TestFailure: one and one make three",
        "{stdout}"
    );
    assert!(!after("FAIL test_exit.lsc (exit 3, ").starts_with("  "), "{stdout}");
    // An `at` that is a byte offset is no place: it follows the message.
    assert_eq!(after("FAIL test_parse.lsc (exit 1, "), "  ParseError: invalid int (at: 2)", "{stdout}");
    assert_eq!(
        after("FAIL test_json.lsc (exit 1, "),
        "  DecodeError: $.xs[2]: expected an int, found a string (at: 14)",
        "{stdout}"
    );
    // The whole error is in the test's output below.
    assert!(
        stdout.contains(
            "lsc::testing::NotEqual: expected 5, actual 4\n  at: test_sum.lsc:5\n  expected: 5\n  actual: 4\n"
        ),
        "{stdout}"
    );
}

/// A process the test started in a group of its own. Where lsc can contain the
/// test (a cgroup this user can write, `cgroup_probe`), it ends with the test,
/// and the output closes with it. Elsewhere (no such cgroup, or macOS) it
/// outlives the test, and when it holds the test's output open, lsc stops
/// waiting for the output 2 s after the test ends, and says so.
#[test]
fn output_held_open_by_a_process_outside_the_group_is_noted() {
    let contained = cgroup_probe::can_contain("output_held_open_by_a_process_outside_the_group_is_noted");
    let dir = fresh("drain");
    // The holder needs the test's own standard output. On macOS the test
    // hands it over as `/dev/fd/1`; on Linux that path is a symbolic link,
    // which a `stdout:` file refuses, so the holder opens the test's
    // descriptor through /proc, and the test waits until it has.
    let source = if cfg!(target_os = "linux") {
        "fn main[proc]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exec 3>/proc/$PPID/fd/1; echo $$ > held.tmp; mv held.tmp held.pid; echo ready; exec /bin/sleep 600 >&3 3>&-\"], group: true)
  child = p!
  line <= child.stdout.read(max: 64)
  if line is IoError: return line
  print(\"started\")
  now child.close()
"
        .to_string()
    } else {
        format!(
            "fn main[proc, fs]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"], stdout: \"/dev/fd/1\", group: true)
  child = p!
  print(\"started\")
  now child.close()
",
            helper("held")
        )
    };
    write(&dir, "test_held.lsc", &source);
    let out = lsc_test(&dir, &["--verbose"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    let pid = pid_in(&dir, "held.pid");
    // A contained test's tree is killed without a wait: give it time to go.
    let alive = if contained { !gone(&pid) } else { !gone_now(&pid) };
    let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
    assert!(stdout.lines().any(|l| l.starts_with("PASS test_held.lsc (")), "{stdout}");
    if contained {
        assert!(!alive, "the process outside the test's group outlived the contained test");
        assert!(!stdout.contains("[lsc test: the output was still open"), "{stdout}");
        return;
    }
    assert!(
        stdout.contains(
            "\nstarted\n[lsc test: the output was still open after the test ended: a process it started outside its process group holds it]\n"
        ),
        "{stdout}"
    );
    assert!(alive, "lsc killed a process outside the test's group");
}

/// A timed-out test whose children hold its standard output: lsc ends it at its
/// limit and does not wait for the holders' end (Nov 26 2026, after a report
/// that a killed test's `/bin/sleep` held the pipe; that report was a timing
/// error, and this test keeps lsc ending such a test at its limit). One
/// holder is in the test's process
/// group, and the kill at the limit ends it. The other left the group (`group:
/// true`, as `setsid` would): it lives on, lsc stops reading 2 s after the kill
/// (tester.lsc, `drainMs`) and says a process outside the group holds the
/// output; except where lsc can contain the test (`cgroup_probe`), where the
/// kill at the limit ends it too, and nothing holds the output. A loaded host
/// may not have started the inside holder before the kill (on macOS no line
/// says it is ready); its pid file then never comes, and `gone_if_started`
/// counts it gone. The limit is 5 s, as in
/// `the_deadline_kills_the_test_and_everything_it_started`. The first run builds
/// both tests; the second, from the cache, is timed: both holders sleep 600 s,
/// and the run ends within 30 s.
#[test]
fn a_timed_out_test_whose_children_hold_its_output_ends_at_its_limit() {
    let contained =
        cgroup_probe::can_contain("a_timed_out_test_whose_children_hold_its_output_ends_at_its_limit");
    let dir = fresh("held-timeout");
    // The test's own standard output, handed to its child: as in
    // `output_held_open_by_a_process_outside_the_group_is_noted`, through
    // /proc on Linux, as `/dev/fd/1` on macOS.
    let program = |name: &str, group: bool| {
        let group = if group { ", group: true" } else { "" };
        if cfg!(target_os = "linux") {
            format!(
                "fn main[proc, clock]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exec 3>/proc/$PPID/fd/1; echo $$ > {name}.tmp; mv {name}.tmp {name}.pid; echo ready; exec /bin/sleep 600 >&3 3>&-\"]{group})
  child = p!
  line <= child.stdout.read(max: 64)
  if line is IoError: return line
  print(\"waiting\")
  await clock.sleepMs(600000)
  now child.close()
"
            )
        } else {
            format!(
                "fn main[proc, clock, fs]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"], stdout: \"/dev/fd/1\"{group})
  child = p!
  print(\"waiting\")
  await clock.sleepMs(600000)
  now child.close()
",
                helper(name)
            )
        }
    };
    write(&dir, "test_inside.lsc", &program("inside", false));
    write(&dir, "test_outside.lsc", &program("outside", true));
    // Kills the holders by pid at each step and, as a guard, when the test
    // ends however it ends, so a failed check never leaves a 600 s sleep
    // on a shared host. It drops before `dir`, whose files it reads.
    let holders = Holders(dir.join("tree"));
    let built = lsc_test(&dir, &["--timeout", "5000ms"]);
    assert_eq!(built.status.code(), Some(1), "{}{}", text(&built.stdout), text(&built.stderr));
    let _ = pid_in(&dir, "outside.pid");
    holders.kill();
    let started = Instant::now();
    let out = lsc_test(&dir, &["--timeout", "5000ms"]);
    let took = started.elapsed();
    let stdout = text(&out.stdout);
    let outside = pid_in(&dir, "outside.pid");
    let inside_gone = gone_if_started(&dir, "inside.pid");
    let outside_alive = if contained { !gone(&outside) } else { !gone_now(&outside) };
    holders.kill();
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    for name in ["test_inside.lsc", "test_outside.lsc"] {
        assert!(
            stdout.lines().any(|l| l.starts_with(&format!("FAIL {name} (timed out after 5000ms"))),
            "{name}:\n{stdout}"
        );
    }
    assert!(took < Duration::from_secs(30), "the run took {took:?}, not its limit and the drain:\n{stdout}");
    assert!(inside_gone, "the holder in the test's group still runs");
    if contained {
        assert!(!outside_alive, "the holder outside the test's group outlived the contained test");
        assert!(
            !stdout.contains("[lsc test: the output was still open"),
            "nothing holds a contained test's output:\n{stdout}"
        );
        return;
    }
    assert!(outside_alive, "lsc killed a process outside the test's group");
    assert!(
        stdout.contains(
            "[lsc test: the output was still open after the test ended: a process it started outside its process group holds it]"
        ),
        "the outside holder is named:\n{stdout}"
    );
    assert_eq!(
        stdout.matches("[lsc test: the output was still open after the test ended").count(),
        1,
        "only the outside holder keeps the output open:\n{stdout}"
    );
}

/// The holders of `a_timed_out_test_whose_children_hold_its_output_ends_at_its_limit`,
/// by their pid files in its tree: `kill` ends any that are running, and
/// so does dropping it.
struct Holders(PathBuf);

impl Holders {
    fn kill(&self) {
        for name in ["inside.pid", "outside.pid"] {
            let path = self.0.join(name);
            if let Ok(pid) = std::fs::read_to_string(&path) {
                let _ = Command::new("/bin/kill").args(["-KILL", pid.trim()]).output();
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

impl Drop for Holders {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Whether process `pid` is gone now.
fn gone_now(pid: &str) -> bool {
    !Command::new("/bin/kill").args(["-0", pid]).output().is_ok_and(|o| o.status.success())
}

/// `// targets:` lines that leave native out skip the test.
#[test]
fn a_targets_line_without_native_skips_the_test() {
    let dir = fresh("targets");
    write(&dir, "test_node.lsc", "// targets: node\nfn main() -> int in 0..255: 3\n");
    write(&dir, "test_both.lsc", "// targets: native, node\nfn main(): pass\n");
    let out = lsc_test(&dir, &["--timeout=10m"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("SKIP test_node.lsc (// targets: node)\n"), "{stdout}");
    assert!(stdout.contains("PASS test_both.lsc ("), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("1 passed, 0 failed, 1 skipped ("), "{stdout}");
}

/// A package's `tests/` folder builds with its manifest and lock, as
/// `lsc run tests/` does: lib/sha1's own tests pass.
#[test]
fn a_package_tests_folder_builds_with_its_manifest() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = fresh("package");
    let out = Command::new(lsc_test_compiler::path())
        .args(["test", "lib/sha1"])
        .current_dir(&root)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("PASS lib/sha1/tests ("), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("1 passed, 0 failed ("), "{stdout}");
    // From inside the folder, `.` is that `tests` folder, as for `lsc run .`.
    let out = Command::new(lsc_test_compiler::path())
        .arg("test")
        .current_dir(root.join("lib/sha1/tests"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("PASS . ("), "{stdout}");
}

/// The search passes over fixtures, test data, a harness's programs and
/// build output (a folder with a cache directory tag, as cargo's `target/`
/// has) unless such a folder is named. A `tests` folder in which several files declare
/// `fn main` holds that many tests, unless it is a package's: that is one
/// program, as `lsc run tests/` builds it.
#[test]
fn the_search_passes_over_fixtures_and_build_output() {
    let dir = fresh("search");
    write(&dir, "fixtures/project/test_fixture.lsc", PASS);
    write(&dir, "app/testdata/test_data.lsc", PASS);
    write(&dir, "pkg/harness/test_driven.lsc", EXIT_3);
    write(&dir, "target/CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55\n# a cache\n");
    write(&dir, "target/tmp/test_built.lsc", EXIT_3);
    // A tag without the signature is not one.
    write(&dir, "out/CACHEDIR.TAG", "not a tag\n");
    write(&dir, "out/test_out.lsc", PASS);
    write(&dir, "multi/tests/test_one.lsc", "fn main():\n  print(\"one\")\n");
    write(&dir, "multi/tests/test_two.lsc", "fn main():\n  print(\"two\")\n");
    write(&dir, "multi/tests/util.lsc", "fn util() -> int: 1\n");
    let out = lsc_test(&dir, &["--list"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "multi/tests/test_one.lsc\nmulti/tests/test_two.lsc\nout/test_out.lsc\n");
    let out = lsc_test(&dir, &["--list", "fixtures", "target", "app/testdata", "pkg/harness"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "fixtures/project/test_fixture.lsc\ntarget/tmp/test_built.lsc\napp/testdata/test_data.lsc\npkg/harness/test_driven.lsc\n"
    );
    let out = lsc_test(&dir, &["--verbose", "multi"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("--- PASS multi/tests/test_one.lsc (") && stdout.contains("\none\n"), "{stdout}");
    assert!(stdout.contains("--- PASS multi/tests/test_two.lsc (") && stdout.contains("\ntwo\n"), "{stdout}");
    assert!(stdout.lines().last().unwrap().starts_with("2 passed, 0 failed ("), "{stdout}");
    // A package's tests folder with two `fn main`s says why it fails.
    write(&dir, "pkg/tests/package.lsc", "Package(\n  name: \"pkg_tests\"\n  version: \"0.1.0\"\n)\n");
    write(&dir, "pkg/tests/test_a.lsc", PASS);
    write(&dir, "pkg/tests/test_b.lsc", PASS);
    let out = lsc_test(&dir, &["pkg"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("FAIL pkg/tests (does not build)\n"), "{stdout}");
    assert!(
        stdout.contains(
            "this `tests` folder has a package.lsc, so it builds as one program, as `lsc run` builds it, but more than one of its files declares `fn main`: test_a.lsc, test_b.lsc."
        ),
        "{stdout}"
    );
}

/// A folder the search cannot read is skipped with the reason, a
/// `test_*.lsc` file that is not UTF-8 fails to build, and the other
/// tests still run.
#[test]
fn what_cannot_be_read_does_not_stop_the_run() {
    let dir = fresh("unreadable");
    write(&dir, "test_pass.lsc", PASS);
    write(&dir, "locked/test_locked.lsc", PASS);
    std::fs::write(dir.join("tree/test_bytes.lsc"), b"\xff\xfe fn main(): pass\n").unwrap();
    let locked = dir.join("tree/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads any folder: then only the file is checked.
    let blocked = std::fs::read_dir(&locked).is_err();
    let out = lsc_test(&dir, &[]);
    let list = lsc_test(&dir, &["--list"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("PASS test_pass.lsc ("), "{stdout}");
    assert!(stdout.contains("FAIL test_bytes.lsc (does not build)\n"), "{stdout}");
    assert!(stdout.contains("test_bytes.lsc: stream did not contain valid UTF-8"), "{stdout}");
    assert!(list.status.success(), "{}", text(&list.stderr));
    assert_eq!(text(&list.stdout), "test_bytes.lsc\ntest_pass.lsc\n");
    if blocked {
        assert!(stdout.contains("SKIP locked (cannot read it: "), "{stdout}");
        assert!(stdout.lines().last().unwrap().starts_with("1 passed, 1 failed, 1 skipped ("), "{stdout}");
        assert!(text(&list.stderr).starts_with("lsc test: passing over locked: cannot read it: "));
    }
}

/// Each misuse is an error that says what to write instead, and runs
/// nothing.
#[test]
fn misuse_says_what_to_write_instead() {
    let dir = fresh("misuse");
    write(&dir, "test_pass.lsc", PASS);
    write(&dir, "notes.txt", "");
    std::fs::create_dir_all(dir.join("tree/empty")).unwrap();
    let cases: &[(&[&str], &str)] = &[
        (&["--jobs", "0"], "`--jobs` takes a whole number from 1 to 256, such as `--jobs 4`, not `0`"),
        (&["--jobs=many"], "`--jobs` takes a whole number from 1 to 256, such as `--jobs 4`, not `many`"),
        (&["--jobs", "+4"], "`--jobs` takes a whole number from 1 to 256, such as `--jobs 4`, not `+4`"),
        (
            &["--timeout", "30"],
            "`--timeout` takes a whole number and its unit, such as `--timeout 30s`, `5m` or `500ms`, not `30`",
        ),
        (
            &["--timeout=0s"],
            "`--timeout 0s` gives a test no time: give it more than 0, such as `--timeout 30s`",
        ),
        (&["--timeout"], "`--timeout` needs a time, such as `--timeout 30s`"),
        (&["--jobs", "2", "--jobs", "3"], "`--jobs` is given twice: give it once"),
        (&["--dev", "--dev"], "`--dev` is given twice: give it once"),
        (&["--target=node", "--target", "node"], "`--target` is given twice: give it once"),
        (&["--bogus"], "`lsc test` has no flag `--bogus`\nusage: lsc test"),
        (
            &["--stack", "16_mib"],
            "`lsc test` builds each test with the default stack budget, and takes no `--stack`: run that test alone with `lsc run --dev --stack <size> <test>`",
        ),
        (&["--memory", "512"], "`--memory 512` is under 1 MiB: give each test at least `1_mib`"),
        (
            &["--target", "node", "--memory", "1_gib"],
            "`--memory` limits native tests only; node keeps its own heap limits: leave out `--target node` or `--memory`",
        ),
        (
            &["test_pass.lsc", "--", "a"],
            "`lsc test` passes no arguments to its tests: run one test with arguments as `lsc run --dev <test> -- <args>`",
        ),
        (&["--target", "aarch64-none"], "build a freestanding image with `lsc build --target aarch64-none`"),
        (
            &["--target", "wasm"],
            "`lsc test` runs tests on native (the default) or with `--target node`; there is no target `wasm`",
        ),
        (
            &["notes.txt"],
            "`notes.txt` is not a .lsc file or a directory: a test is an `it` block in a test file, `x.test.lsc`, or a `test_*.lsc` file that declares `fn main`",
        ),
        (&["missing"], "cannot read `missing`: "),
        (
            &["empty"],
            "no tests under `empty`: a test is an `it` block in a test file, `x.test.lsc`, or a `test_*.lsc` file that declares `fn main`, or a directory named `tests` that is one program (it has a package.lsc, or one of its files declares `fn main`); hidden, vendor, node_modules, fixtures, testdata and harness directories, and those with a CACHEDIR.TAG, are searched only when named; name any other .lsc file to run it as a test",
        ),
        (
            &["--filter", "zzz"],
            "no test's path or name contains `zzz`: `lsc test --list` prints the tests it finds",
        ),
    ];
    for (args, message) in cases {
        let out = lsc_test(&dir, args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains(message), "{args:?}: {stderr}");
        assert!(out.stdout.is_empty(), "{args:?}: {}", text(&out.stdout));
    }
    // `--help` among any flags prints the usage, and `lsc --help` names
    // the command with every flag.
    for args in [&["--help"][..], &["--help", "extra"], &["-h", "--bogus"]] {
        let help = lsc_test(&dir, args);
        assert!(help.status.success(), "{args:?}");
        assert!(text(&help.stdout).starts_with("usage: lsc test"), "{args:?}");
    }
    let help = Command::new(lsc_test_compiler::path()).arg("--help").output().unwrap();
    let usage = text(&help.stdout);
    assert!(usage.contains("\n  lsc test [--target node]"), "{usage}");
    assert!(usage.contains("[--verbose] [--dep <name>=<dir>]... [<file | dir>...]"), "{usage}");
}

/// `LSC_TEST_BUILD_POOL` (compiler/lsc/build_pool.lsc) with `value`, and
/// the test's other words, as `lsc_test` runs it.
fn lsc_test_pooled(dir: &Path, value: &str, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg("test")
        .args(args)
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TEST_BUILD_POOL", value)
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .output()
        .unwrap()
}

/// A pool that does not parse refuses before any test is found, naming
/// the variable and its form, and never runs unbounded; an empty one is no
/// pool, as when it is unset.
#[test]
fn a_build_pool_that_does_not_parse_refuses_at_the_start() {
    let dir = fresh("pool-refuse");
    write(&dir, "test_pass.lsc", PASS);
    let pool = dir.join("pool");
    let absolute = pool.to_str().unwrap();
    for value in [
        "32".to_string(),
        format!("0:{absolute}"),
        format!("1025:{absolute}"),
        format!("x:{absolute}"),
        format!(":{absolute}"),
        "4:relative/pool".to_string(),
        "4:".to_string(),
    ] {
        let out = lsc_test_pooled(&dir, &value, &["--list"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{value}: {err}");
        assert!(err.contains(&format!("LSC_TEST_BUILD_POOL={value} is not a pool")), "{value}: {err}");
        assert!(err.contains("takes `<slots>:<folder>`"), "{value}: {err}");
        assert!(text(&out.stdout).is_empty(), "{value}: listed {}", text(&out.stdout));
    }
    let out = lsc_test_pooled(&dir, "", &["--list"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "test_pass.lsc\n");
    assert!(!pool.exists(), "a refused or empty pool made its folder");
}

/// A build that misses the cache waits for a slot before its compilers
/// start: with the pool's one slot held from outside, `lsc test` builds
/// nothing and runs nothing, and says on standard error after 3 s what it
/// waits for; once the slot is let go, the test builds and passes, its
/// verdict says how long it waited, and the run's last lines on standard
/// error say what the pool's builds waited in all.
#[test]
fn a_build_waits_for_a_slot_of_the_pool_before_it_starts() {
    let dir = fresh("pool-wait");
    write(&dir, "test_pass.lsc", PASS);
    let pool = dir.join("pool");
    std::fs::create_dir_all(&pool).unwrap();
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pool.join("slot.0"))
        .unwrap();
    held.lock().unwrap();
    let mut lsc = Command::new(lsc_test_compiler::path())
        .arg("test")
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TEST_BUILD_POOL", format!("1:{}", pool.display()))
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A build of this test takes seconds; held out of the pool for 6, lsc
    // test has neither ended nor started a compiler, and has said why
    // (after 3 s of waiting).
    std::thread::sleep(Duration::from_secs(6));
    if lsc.try_wait().unwrap().is_some() {
        let out = lsc.wait_with_output().unwrap();
        panic!("lsc test ended with the pool's one slot held: {}{}", text(&out.stdout), text(&out.stderr));
    }
    let children = Command::new("pgrep").args(["-P", &lsc.id().to_string()]).output().unwrap();
    assert!(
        text(&children.stdout).trim().is_empty(),
        "lsc test started {} with no slot",
        text(&children.stdout)
    );
    drop(held);
    let out = lsc.wait_with_output().unwrap();
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{stdout}{stderr}");
    let verdict =
        stdout.lines().find(|l| l.starts_with("PASS test_pass.lsc")).unwrap_or_else(|| panic!("{stdout}"));
    assert!(verdict.contains(" for a build slot"), "{verdict}");
    assert!(
        stderr.contains(
            "lsc test: test_pass.lsc waits for a build slot: all 1 of LSC_TEST_BUILD_POOL's slots in "
        ),
        "{stderr}"
    );
    assert!(stderr.contains("lsc test: 1 build waited "), "{stderr}");
    assert!(stderr.contains("for LSC_TEST_BUILD_POOL's 1 slot (the longest "), "{stderr}");
    assert!(stdout.trim_end().ends_with(")") && stdout.contains("1 passed, 0 failed"), "{stdout}");
    // A second run hits the cache, takes no slot and waits for none.
    let again = lsc_test_pooled(&dir, &format!("1:{}", pool.display()), &[]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert!(!text(&again.stdout).contains("build slot"), "{}", text(&again.stdout));
    // Nothing waited, so the run says nothing of the pool: its standard
    // error is as a run's with no pool.
    assert!(!text(&again.stderr).contains("LSC_TEST_BUILD_POOL"), "{}", text(&again.stderr));
}

/// A pool that held no build up says nothing of itself: with
/// `LSC_TEST_BUILD_POOL` set and slots to spare, `lsc test`'s standard
/// error is byte for byte a run's with no pool, so a test that reads a
/// child `lsc test`'s exact standard error passes under our CI's pool
/// (lul-peakmem, Nov 21: compiler_lsc_front's stand-aside case). The
/// closing line comes only after a wait of a second or more, as
/// `a_build_waits_for_a_slot_of_the_pool_before_it_starts` checks.
#[test]
fn a_pool_that_held_nobody_up_leaves_standard_error_as_it_is() {
    let plain_dir = fresh("pool-quiet-plain");
    write(&plain_dir, "test_pass.lsc", PASS);
    let plain = lsc_test(&plain_dir, &[]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let pooled_dir = fresh("pool-quiet-pooled");
    write(&pooled_dir, "test_pass.lsc", PASS);
    let pool = pooled_dir.join("pool");
    std::fs::create_dir_all(&pool).unwrap();
    let pooled = lsc_test_pooled(&pooled_dir, &format!("4:{}", pool.display()), &[]);
    assert!(pooled.status.success(), "{}", text(&pooled.stderr));
    assert_eq!(
        text(&pooled.stderr),
        text(&plain.stderr),
        "a pool that held nobody up changed standard error"
    );
}

/// A test that runs `lsc test` itself shares its pool, and a pool of one
/// slot does not deadlock: the outer test's build gives its slot back
/// before the test runs, so the inner `lsc test`'s build takes it. The
/// outer test passes its environment on (`inherit: true`), as a tool's
/// test that runs lsc does, so the inner run names the same pool.
#[test]
fn a_nested_lsc_test_queues_on_the_same_pool_without_a_deadlock() {
    let dir = fresh("pool-nested");
    write(&dir, "inner/test_pass.lsc", PASS);
    write(
        &dir,
        "outer/test_nest.lsc",
        "error struct NestedFailed:
  status: int

fn main[proc, env]() -> null | IoError | NestedFailed:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exec \\\"$NESTED_LSC\\\" test \\\"$NESTED_DIR\\\"\"], inherit: true)
  child = p!
  let waiting = true
  let status = 0
  while waiting:
    waited <= child.wait(timeout_ms: 1000)
    if waited is int:
      now status = waited
      now waiting = false
  now child.close()
  if status != 0: return NestedFailed(status: status)
  null
",
    );
    let pool = dir.join("pool");
    let mut lsc = Command::new(lsc_test_compiler::path())
        .args(["test", "outer"])
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TEST_BUILD_POOL", format!("1:{}", pool.display()))
        .env("NESTED_LSC", lsc_test_compiler::path())
        .env("NESTED_DIR", dir.join("tree/inner"))
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Two builds one after the other take seconds; a deadlock never ends.
    let start = Instant::now();
    while lsc.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(600) {
            let _ = lsc.kill();
            let out = lsc.wait_with_output().unwrap();
            panic!(
                "a nested lsc test on a one-slot pool never ended: {}{}",
                text(&out.stdout),
                text(&out.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = lsc.wait_with_output().unwrap();
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stdout).contains("PASS outer/test_nest.lsc"), "{}", text(&out.stdout));
    assert!(pool.join("slot.0").exists(), "the pool's slot file was never made");
}

/// A stop reaches a build queued for a slot: SIGTERM ends `lsc test` by
/// the same signal within 3 s, though the pool's one slot is still held
/// from outside. The bound is under `watchStops`' 5 s backstop
/// (compiler/lsc/tester.lsc), after which lsc test ends by the signal
/// whatever its workers do: so the wait itself must have ended on the
/// stop. The test's cache flight, which it took before its slot, is left
/// unmarked (no `f`, cache.lsc's `cacheFlightFailed`), as for a build a
/// stop ended, and a later run builds the test.
#[test]
fn a_stop_ends_a_build_queued_for_a_slot_at_once() {
    let dir = fresh("pool-stop");
    write(&dir, "test_pass.lsc", PASS);
    let pool = dir.join("pool");
    std::fs::create_dir_all(&pool).unwrap();
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pool.join("slot.0"))
        .unwrap();
    held.lock().unwrap();
    let mut lsc = Command::new(lsc_test_compiler::path())
        .arg("test")
        .current_dir(dir.join("tree"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TEST_BUILD_POOL", format!("1:{}", pool.display()))
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(lsc.try_wait().unwrap().is_none(), "lsc test ended with the pool's one slot held");
    let sent = Command::new("/bin/kill").args(["-TERM", &lsc.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let start = Instant::now();
    while lsc.try_wait().unwrap().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "lsc test ran on 3 s after SIGTERM while queued: the slot wait did not end on the stop"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = lsc.wait_with_output().unwrap();
    assert_eq!(out.status.signal(), Some(15), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let flights = files_named(&dir.join("cache"), ".flight");
    assert!(!flights.is_empty(), "the test took no cache flight before its slot");
    for flight in &flights {
        let state = std::fs::read(flight).unwrap();
        assert_ne!(state.first(), Some(&b'f'), "{} is marked failed after a stop", flight.display());
    }
    drop(held);
    let again = lsc_test_pooled(&dir, &format!("1:{}", pool.display()), &[]);
    assert!(again.status.success(), "{}{}", text(&again.stdout), text(&again.stderr));
    assert!(text(&again.stdout).contains("1 passed, 0 failed"), "{}", text(&again.stdout));
}

/// The files under `dir`, at any depth, whose names end with `suffix`.
fn files_named(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_named(&path, suffix));
        } else if path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(suffix)) {
            found.push(path);
        }
    }
    found
}

/// The kill switch, `LSC_TEST_CONTAIN=off`, gives the old behaviour
/// exactly on a host that can contain: a process the test started in a
/// group of its own outlives it, and holds its output open until lsc stops
/// reading and says so. Any other value contains, as unset does.
/// On a host that can't contain there is nothing to switch off: the test
/// says so and checks nothing more.
#[test]
fn the_contain_switch_off_keeps_the_test_in_its_group_alone() {
    let test = "the_contain_switch_off_keeps_the_test_in_its_group_alone";
    if !cgroup_probe::can_contain(test) {
        return;
    }
    let source = "fn main[proc]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exec 3>/proc/$PPID/fd/1; echo $$ > held.tmp; mv held.tmp held.pid; echo ready; exec /bin/sleep 600 >&3 3>&-\"], group: true)
  child = p!
  line <= child.stdout.read(max: 64)
  if line is IoError: return line
  print(\"started\")
  now child.close()
";
    let note = "[lsc test: the output was still open after the test ended: a process it started outside its process group holds it]";
    for (value, kept) in [("off", true), ("on", false)] {
        let dir = fresh(&format!("contain-switch-{value}"));
        write(&dir, "test_held.lsc", source);
        let out = lsc_in_with(&dir, "test", &["--verbose"], &[("LSC_TEST_CONTAIN", value)]);
        let stdout = text(&out.stdout);
        let pid = pid_in(&dir, "held.pid");
        let alive = if kept { !gone_now(&pid) } else { !gone(&pid) };
        let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
        assert!(out.status.success(), "LSC_TEST_CONTAIN={value}: {stdout}{}", text(&out.stderr));
        assert_eq!(
            alive, kept,
            "LSC_TEST_CONTAIN={value}: the holder outside the group alive: {alive}\n{stdout}"
        );
        assert_eq!(stdout.contains(note), kept, "LSC_TEST_CONTAIN={value}: the note\n{stdout}");
    }
}
