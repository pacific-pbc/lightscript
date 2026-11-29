//! `lsc test --target node` (stdlib roadmap S1-26; `lsc doc testing`):
//! the tests tests/lsc_test.rs runs natively, built and run with node. A
//! test passes, fails and prints the same way on both targets, a
//! `// targets: native` test is skipped, and the deadline kills a test's
//! process group on node too.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A fresh folder for one test, removed when the test ends.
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

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> Fresh {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_lsc_test")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Fresh(dir.canonicalize().unwrap())
}

fn write(dir: &Path, path: &str, source: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, source).unwrap();
}

fn lsc_test(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg("test")
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// The lines that name a test, without their times, in path order.
fn verdicts(stdout: &str) -> Vec<String> {
    let mut lines: Vec<String> = stdout
        .lines()
        .filter(|l| ["PASS ", "FAIL ", "SKIP "].iter().any(|p| l.starts_with(p)))
        .map(|l| {
            // `PASS path (12 ms, built in 1.0 s)` -> `PASS path`, keeping an
            // exit status or a skip's reason.
            let (head, note) = l.split_once(" (").unwrap();
            match note.split_once(", ") {
                Some((exit, _)) if exit.starts_with("exit ") => format!("{head} ({exit})"),
                _ if l.starts_with("SKIP ") => l.to_string(),
                _ => head.to_string(),
            }
        })
        .collect();
    lines.sort_by(|a, b| a[5..].cmp(&b[5..]));
    lines
}

/// The same tests give the same verdicts and the same failure output on
/// both targets, but for a test that names only one target.
#[test]
fn node_runs_the_tests_native_runs_with_the_same_verdicts() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("verdicts");
    write(&dir, "test_pass.lsc", "fn main():\n  print(\"hello from a passing test\")\n");
    write(
        &dir,
        "test_fail.lsc",
        "error struct TestFailure:\n  message: str\n\nfn main[log]() -> null | TestFailure:\n  _ <= log.out(\"checking\")\n  TestFailure(message: \"one and one make three\")\n",
    );
    write(&dir, "sub/test_exit.lsc", "fn main() -> int in 0..255:\n  print(\"exiting 3\")\n  3\n");
    write(&dir, "pkg/tests/main.lsc", "fn main():\n  print(helper())\n");
    write(&dir, "pkg/tests/helper.lsc", "fn helper() -> str: \"helped\"\n");
    write(&dir, "test_native.lsc", "// targets: native\nfn main(): pass\n");
    write(&dir, "test_node.lsc", "// targets: node\nfn main(): pass\n");
    let native = lsc_test(&dir, &[]);
    let node = lsc_test(&dir, &["--target", "node"]);
    let (native_out, node_out) = (text(&native.stdout), text(&node.stdout));
    assert_eq!(native.status.code(), Some(1), "{native_out}{}", text(&native.stderr));
    assert_eq!(node.status.code(), Some(1), "{node_out}{}", text(&node.stderr));
    assert_eq!(
        verdicts(&node_out),
        [
            "PASS pkg/tests",
            "FAIL sub/test_exit.lsc (exit 3)",
            "FAIL test_fail.lsc (exit 1)",
            "SKIP test_native.lsc (// targets: native)",
            "PASS test_node.lsc",
            "PASS test_pass.lsc",
        ],
        "{node_out}"
    );
    assert_eq!(
        verdicts(&native_out),
        [
            "PASS pkg/tests",
            "FAIL sub/test_exit.lsc (exit 3)",
            "FAIL test_fail.lsc (exit 1)",
            "PASS test_native.lsc",
            "SKIP test_node.lsc (// targets: node)",
            "PASS test_pass.lsc",
        ],
        "{native_out}"
    );
    for stdout in [&native_out, &node_out] {
        assert!(stdout.contains("\nchecking\nTestFailure: one and one make three\n"), "{stdout}");
        assert!(stdout.contains("\nexiting 3\n"), "{stdout}");
        assert!(!stdout.contains("hello from a passing test"), "{stdout}");
        assert!(stdout.lines().last().unwrap().starts_with("3 passed, 2 failed, 1 skipped ("), "{stdout}");
    }
}

/// stdlib S1-27: on node too, a failed check's place and message print
/// under its verdict, and its error with every field in its output.
#[test]
fn a_failed_check_prints_its_place_and_message_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("reported");
    write(
        &dir,
        "test_sum.lsc",
        "import lsc/testing\n\nfn main() -> null | testing.Failure:\n  testing.expect(1 < 2, \"ordered\")!\n  testing.expectEqual(\"ab\", \"abc\")!\n",
    );
    // An `at` that is a byte offset is no place: it follows the message,
    // as natively (tests/lsc_test.rs).
    write(&dir, "test_parse.lsc", "fn main() -> null | ParseError:\n  n = int.parse(\"12x\")!\n  print(n)\n");
    write(
        &dir,
        "test_json.lsc",
        "import lsc/json\n\nstruct P:\n  xs: List<int>\n\nfn main() -> null | json.DecodeError:\n  p = json.decode<P>(\"{\\\"xs\\\": [1, 2, \\\"three\\\"]}\")!\n  print(p.xs.length())\n",
    );
    let out = lsc_test(&dir, &["--target", "node"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    let after = |verdict: &str| {
        let at = lines
            .iter()
            .position(|l| l.starts_with(verdict))
            .unwrap_or_else(|| panic!("{verdict}: {stdout}"));
        lines.get(at + 1).copied().unwrap_or("")
    };
    assert_eq!(
        after("FAIL test_sum.lsc (exit 1, "),
        "  test_sum.lsc:5: expected \"abc\", actual \"ab\"",
        "{stdout}"
    );
    assert_eq!(after("FAIL test_parse.lsc (exit 1, "), "  ParseError: invalid int (at: 2)", "{stdout}");
    assert_eq!(
        after("FAIL test_json.lsc (exit 1, "),
        "  DecodeError: $.xs[2]: expected an int, found a string (at: 14)",
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "lsc::testing::NotEqual: expected \"abc\", actual \"ab\"\n  at: test_sum.lsc:5\n  expected: \"abc\"\n  actual: \"ab\"\n"
        ),
        "{stdout}"
    );
}

/// On node the deadline kills the test's process group: node and the
/// process the test started. The child sleeps 600 s, long past any build,
/// so only lsc can have ended it; the limit starts once the test is built.
#[test]
fn the_deadline_kills_a_node_test_and_what_it_started() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("deadline");
    write(
        &dir,
        "test_hang.lsc",
        "fn main[proc, clock]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"echo $$ > hang.tmp; mv hang.tmp hang.pid; exec /bin/sleep 600\"])
  child = p!
  print(\"waiting\")
  await clock.sleepMs(600000)
  now child.close()
",
    );
    let out = lsc_test(&dir, &["--target", "node", "--timeout", "5s"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(stdout.lines().any(|l| l.starts_with("FAIL test_hang.lsc (timed out after 5s")), "{stdout}");
    assert!(stdout.contains("\nwaiting\n[lsc test: the test ran past its 5s limit"), "{stdout}");
    let pid = std::fs::read_to_string(dir.join("hang.pid")).unwrap().trim().to_string();
    let start = Instant::now();
    loop {
        let alive = Command::new("/bin/kill").args(["-0", &pid]).output().is_ok_and(|o| o.status.success());
        if !alive {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "the hung test's child {pid} still runs");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A test that does not build on node because it uses what node lacks
/// fails with the error alone, as `lsc run --target node` prints it: the
/// reference topic line, which would not help, is left out.
#[test]
fn a_node_gap_fails_without_the_reference_line() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("gap");
    write(
        &dir,
        "test_gap.lsc",
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [], group: true)\n  child = p!\n  now child.close()\n",
    );
    write(&dir, "test_bad.lsc", "fn main():\n  x: int = \"s\"\n");
    let out = lsc_test(&dir, &["--target", "node"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    let gap = stdout.find("--- FAIL test_gap.lsc (does not build)\n").expect(&stdout);
    assert!(stdout[gap..].contains(": not yet on the node target\n\n0 passed, 2 failed ("), "{stdout}");
    // Any other compile error still names its topic.
    assert!(stdout.contains("found `str`\nthe language reference"), "{stdout}");
}

/// A flood of output is cut the same way on both targets: the failure
/// blocks match byte for byte.
#[test]
fn a_flood_of_output_is_cut_the_same_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("flood");
    let line = "x".repeat(99);
    write(
        &dir,
        "test_flood.lsc",
        &format!(
            "fn main() -> int in 0..255:\n  print(\"first\")\n  let i = 0\n  while i < 30000:\n    print(\"{line}\")\n    now i = i + 1\n  print(\"last\")\n  1\n"
        ),
    );
    let block = |args: &[&str]| {
        let out = lsc_test(&dir, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        // From the end of the `--- FAIL` header to the summary.
        let at = stdout.find("\n--- FAIL test_flood.lsc (exit 1, ").expect("a failure block");
        let body = &stdout[at + 1..];
        let body = &body[body.find('\n').unwrap() + 1..];
        body[..body.rfind("\n0 passed, 1 failed (").unwrap()].to_string()
    };
    let native = block(&[]);
    let node = block(&["--target", "node"]);
    assert!(
        native.contains("\n[lsc test: 1951435 bytes of output left out here]\n"),
        "{} bytes",
        native.len()
    );
    assert!(native.starts_with("first\n") && native.ends_with("\nlast\n"), "{} bytes", native.len());
    assert!(native == node, "native {} bytes, node {} bytes", native.len(), node.len());
}

/// A node build takes a slot of `LSC_TEST_BUILD_POOL` too, as a native
/// build that misses the cache does (compiler/lsc2/tester.lsc,
/// `pooledNodeTest`): with the pool's one slot held from outside, `lsc test
/// --target node` waits; once it is let go, the test passes, its verdict
/// says how long it waited, and it gave the slot back, so a second run
/// takes it at once.
#[test]
fn a_node_build_waits_for_a_slot_of_the_pool() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("pool");
    write(&dir, "test_pass.lsc", "fn main():\n  print(\"hello from a passing test\")\n");
    let pool = dir.join("pool");
    std::fs::create_dir_all(&pool).unwrap();
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pool.join("slot.0"))
        .unwrap();
    held.lock().unwrap();
    let value = format!("1:{}", pool.display());
    let run = || {
        Command::new(lsc_test_compiler::path())
            .args(["test", "--target", "node", "test_pass.lsc"])
            .current_dir(&*dir)
            .env("XDG_CACHE_HOME", dir.join(".cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_TEST_BUILD_POOL", &value)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let mut lsc = run();
    std::thread::sleep(Duration::from_secs(4));
    assert!(lsc.try_wait().unwrap().is_none(), "lsc test --target node ended with the pool's one slot held");
    drop(held);
    let out = lsc.wait_with_output().unwrap();
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{stdout}{stderr}");
    let verdict =
        stdout.lines().find(|l| l.starts_with("PASS test_pass.lsc")).unwrap_or_else(|| panic!("{stdout}"));
    assert!(verdict.contains(" for a build slot"), "{verdict}");
    assert!(stderr.contains("lsc test: 1 build waited "), "{stderr}");
    // The slot came back: a second run (node builds are not cached) takes
    // it with no wait to speak of, so it says nothing of the pool.
    let again = run().wait_with_output().unwrap();
    assert!(again.status.success(), "{}{}", text(&again.stdout), text(&again.stderr));
    assert!(!text(&again.stdout).contains("for a build slot"), "{}", text(&again.stdout));
    assert!(!text(&again.stderr).contains("LSC_TEST_BUILD_POOL"), "{}", text(&again.stderr));
}
