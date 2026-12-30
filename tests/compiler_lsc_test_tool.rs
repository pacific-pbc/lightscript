//! L10's test files in lsc (docs/l10-test-tool.md): `--tests` builds a
//! folder with its test files, as `lsc test` does. Its comparisons with the
//! Rust lsc (the same `main` text, and the Rust lsc's own error lines) went
//! with the Rust lsc's sources; each test keeps the
//! fixed lines and outcomes it asked of lsc.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc.rs"]
mod shared_lsc;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh scratch folder, removed when the test ends.
struct Fresh(PathBuf);

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fresh(name: &str) -> Fresh {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler_lsc_test_tool")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Fresh(dir)
}

/// `program args`, run from the repository with `scratch/cache` as its
/// cache home.
fn run(program: &Path, args: &[&str], scratch: &Path) -> Output {
    run_in(&root(), program, args, scratch)
}

/// `program args`, run from `dir` with `scratch/cache` as its cache home.
fn run_in(dir: &Path, program: &Path, args: &[&str], scratch: &Path) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", scratch.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .checked_output()
}

/// The first line of `out` that holds an error, as `path:line:col: error:
/// message`, without lsc's `CompileError: `.
fn error_line(out: &Output) -> Option<String> {
    let all = text(&out.stdout) + &text(&out.stderr);
    all.lines()
        .find(|line| line.contains(": error: "))
        .map(|line| line.strip_prefix("CompileError: ").unwrap_or(line).to_string())
}

fn shown(out: &Output) -> String {
    format!("status {}\nstdout:\n{}\nstderr:\n{}", out.status, text(&out.stdout), text(&out.stderr))
}

/// tests/compiler_lsc_test_tool/test_build_error: a folder whose test file
/// calls a function no file declares. Builds of the folder without `--tests` leave the test file out
/// and pass; lsc's `--tests` builds give the test file's error.
#[test]
fn tests_builds_take_a_folders_test_files() {
    let scratch = fresh("test_build_error");
    let folder = "tests/compiler_lsc_test_tool/test_build_error";
    let lsc = lsc();

    let out = run(lsc, &["check", "--dev", folder], &scratch.0);
    assert!(out.status.success(), "lsc check leaves the test file out\n{}", shown(&out));

    let built = scratch.0.join("out");
    let built = built.to_str().unwrap();
    // `--tests` is a dev build, and on node a program, so `check` needs no
    // `--dev` and node no `--main`.
    let runs: [&[&str]; 9] = [
        &["check", "--dev", "--tests", folder],
        &["check", "--tests", folder],
        &["build", "--tests", folder, "-o", built],
        &["build", "--dev", "--tests", folder, "-o", built],
        &["build", "--target", "node", "--tests", folder, "-o", built],
        &["--tests", folder, "-o", built],
        &[folder, "--tests", "-o", built],
        &["--target", "node", "--main", "--tests", folder, "-o", built],
        &["--target", "node", "--tests", folder, "-o", built],
    ];
    for args in runs {
        let out = run(lsc, args, &scratch.0);
        assert!(!out.status.success(), "lsc {args:?} passes\n{}", shown(&out));
        let line = error_line(&out).unwrap_or_default();
        assert!(line.contains("unknown function `missing`"), "lsc {args:?}: {line}\n{}", shown(&out));
    }

    for args in [
        &["check", "--tests", "--tests", folder][..],
        &["--tests", "--tests", folder, "-o", built][..],
        &["--target", "node", "--tests", "--tests", folder, "-o", built][..],
        &["build", "--tests", "--tests", folder, "-o", built][..],
    ] {
        let out = run(lsc, args, &scratch.0);
        let all = text(&out.stdout) + &text(&out.stderr);
        assert!(
            !out.status.success() && all.contains("`--tests` is given twice"),
            "lsc {args:?}\n{}",
            shown(&out)
        );
    }
    // `--tests` with `--lib`, and with `--target js`, a library, is refused.
    for args in [
        &["check", "--tests", "--lib", folder][..],
        &["build", "--target", "js", "--tests", folder, "-o", built][..],
    ] {
        let out = run(lsc, args, &scratch.0);
        assert!(
            !out.status.success() && text(&out.stderr).contains("--tests"),
            "lsc {args:?} refuses `--tests`\n{}",
            shown(&out)
        );
    }
    // lsc's own `--target js` form refuses `--tests` too.
    let out = run(lsc, &["--target", "js", "--tests", folder, "-o", built], &scratch.0);
    let all = text(&out.stdout) + &text(&out.stderr);
    assert!(
        !out.status.success() && all.contains("`--target js` builds a library"),
        "lsc --target js --tests\n{}",
        shown(&out)
    );
}

/// Without `-o`, a build names its output after its one file. A folder's
/// test files count under `--tests`, so a folder of one file and its test
/// file needs `-o`.
#[test]
fn a_tests_build_counts_the_test_files_for_its_output() {
    let scratch = fresh("default_out");
    let tree = scratch.0.join("tree");
    write(&tree, "one/main.lsc", "fn main[log]():\n  log(\"x\")\n");
    write(&tree, "one/main.test.lsc", "it \"passes\":\n  pass\n");
    let words = "building several files needs `-o <out>`";
    let out = run_in(&tree, lsc(), &["build", "--tests", "one"], &scratch.0);
    assert!(
        !out.status.success() && text(&out.stderr).contains(words),
        "lsc build --tests one\n{}",
        shown(&out)
    );
    assert!(!tree.join("one/main").exists(), "the build writes no one/main");
}

/// A test build is the dev build `lsc test` makes: a test that calls
/// `print` checks without `--dev`, where a prod check refuses it.
#[test]
fn a_tests_check_is_a_dev_build() {
    let scratch = fresh("printing");
    let tree = scratch.0.join("tree");
    write(&tree, "printing/main.lsc", "fn main[log]():\n  log(\"x\")\n");
    write(&tree, "printing/main.test.lsc", "it \"prints\":\n  print(\"hi\")\n");
    for words in [&["check", "--tests", "printing"][..], &["test", "printing"][..]] {
        let out = run_in(&tree, lsc(), words, &scratch.0);
        assert!(
            out.status.success() && error_line(&out).is_none(),
            "lsc {} passes, with no error\n{}",
            words.join(" "),
            shown(&out)
        );
    }
}

/// A folder whose test files hold no `it`: lsc's `--tests` builds
/// check and build it, and the program runs no test and exits 0. The
/// written `main` once had `names = []` with no element type, an error at
/// line 2^30 + n of the folder's last file.
#[test]
fn a_tests_build_of_a_folder_with_no_it_runs_no_test() {
    let scratch = fresh("no_it");
    let tree = scratch.0.join("tree");
    write(&tree, "empty/e.test.lsc", "describe \"nothing\":\n  x = 1\n");
    write(&tree, "empty/h.lsc", "pub fn h() -> int:\n  1\n");
    let built = scratch.0.join("out");
    let built = built.to_str().unwrap();
    let out = run_in(&tree, lsc(), &["check", "--tests", "empty"], &scratch.0);
    assert!(
        out.status.success() && error_line(&out).is_none(),
        "lsc check --tests empty passes\n{}",
        shown(&out)
    );
    let out = run_in(&tree, lsc(), &["build", "--tests", "empty", "-o", built], &scratch.0);
    assert!(
        out.status.success() && error_line(&out).is_none(),
        "lsc build --tests empty passes\n{}",
        shown(&out)
    );
    let ran = Command::new(built).current_dir(&tree).checked_output();
    assert_eq!(ran.status.code(), Some(0), "lsc's build runs no test\n{}", shown(&ran));
    assert_eq!(text(&ran.stderr), "", "lsc's build prints nothing");
}

/// A valid test file: lsc passes it, checking the `main` it writes for it
/// and its helpers, whose `lscTestFailed` takes the `Equal` bound, as it
/// checks the tests.
#[test]
fn a_valid_test_file_checks_with_the_written_main() {
    let scratch = fresh("valid");
    for file in
        ["tests/compiler_lsc_test_tool/names.test.lsc", "tests/compiler_lsc_test_tool/counter.test.lsc"]
    {
        let out = run(lsc(), &["check", "--dev", file], &scratch.0);
        let all = text(&out.stdout) + &text(&out.stderr);
        assert!(
            out.status.success() && error_line(&out).is_none() && !all.contains("stands aside"),
            "lsc check passes {file}\n{}",
            shown(&out)
        );
    }
}

/// Writes `source` at `path` under `tree`.
fn write(tree: &Path, path: &str, source: &str) {
    let path = tree.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, source).unwrap();
}

/// A test build that imports a folder: the folder's own test files stay
/// out. The imported folder's test file does not parse, so lsc reading it
/// would give its parse error, before the root test file's.
#[test]
fn an_imported_folder_brings_no_tests() {
    let scratch = fresh("linked");
    let tree = scratch.0.join("tree");
    write(&tree, "linked/main.lsc", "import util\n\nfn main[log]():\n  log(util.twice(2).text())\n");
    write(&tree, "linked/main.test.lsc", "import util\n\nit \"twice\":\n  n = util.twice(2)\n  missing()\n");
    write(&tree, "linked/util/u.lsc", "pub fn twice(n: int in 0..100) -> int:\n  n * 2\n");
    write(&tree, "linked/util/u.test.lsc", "it \"broken\" pass\n");

    for args in [
        &["check", "--dev", "--tests", "linked"][..],
        &["--target", "node", "--main", "--tests", "linked", "-o", "out.mjs"][..],
    ] {
        let out = run_in(&tree, lsc(), args, &scratch.0);
        let line = error_line(&out).unwrap_or_default();
        assert!(
            line.starts_with("linked/main.test.lsc:") && line.contains("unknown function `missing`"),
            "lsc {args:?} reports the root test file's error\n{}",
            shown(&out)
        );
    }
}

/// A package of `caps` under `tree`, at `name`: its package.lsc, and
/// files.lsc, whose `noted` reads a file with `fs.read` and `note` writes
/// one with `fs.write`.
fn package(tree: &Path, name: &str, caps: &str) {
    write(
        tree,
        &format!("{name}/package.lsc"),
        &format!(
            "Package(\n  name: \"parts/{name}\"\n  version: \"0.1.0\"\n  capabilities: [{caps}]\n  deps: []\n)\n"
        ),
    );
    write(
        tree,
        &format!("{name}/files.lsc"),
        "fn noted[fs.read](path: str) -> str | IoError:\n  text <= fs.readTextStrict(path)\n  text\n\nfn note[fs.write](path: str, text: str) -> null | IoError:\n  await fs.writeText(path, text)!\n  null\n",
    );
    write(tree, &format!("{name}/kept.txt"), "kept\n");
}

/// The top of each test file below: `same` fails a test when `actual` is
/// not `expected`.
const SAME: &str = "error struct PartsCheck:\n  message: str\n\nfn same(what: str, actual: str, expected: str) -> null | PartsCheck:\n  if actual == expected: return null\n  PartsCheck(message: f'${what}: expected ${expected}, got ${actual}')\n\n";

/// A test build's `main` holds each capability its tests name, as they
/// name it, where it once held each one's root, `fs` for `fs.read`; a
/// root that is listed takes its parts in (test_blocks.lsc,
/// `testMainCapabilities`). So a package that declares `fs.read` and `fs.write` and not
/// `fs`, as compiler/lsc's does, tests with them; one that declares `fs`
/// still tests a test of `fs`, of `fs` and `fs.read`, and of `fs.read`
/// under a `describe` of `fs`; and a test still gets no more than its
/// package declares.
#[test]
fn a_tests_main_holds_the_capabilities_its_tests_name() {
    let scratch = fresh("parts");
    let tree = scratch.0.join("tree");

    package(&tree, "parts", "args, fs.read, fs.write, log");
    write(
        &tree,
        "parts/files.test.lsc",
        &format!(
            "{SAME}it \"reads a file\" [fs.read]:\n  text <= noted(\"parts/kept.txt\")\n  same(\"parts/kept.txt\", text!, \"kept\\n\")!\n\nit \"writes a file\" [fs.write]:\n  await note(\"parts/written.txt\", \"written\\n\")!\n\nit \"writes a file and reads it back\" [fs.read, fs.write]:\n  await note(\"parts/both.txt\", \"both\\n\")!\n  text <= noted(\"parts/both.txt\")\n  same(\"parts/both.txt\", text!, \"both\\n\")!\n"
        ),
    );
    for words in [&["check", "--tests", "parts"][..], &["test", "parts"][..]] {
        let out = run_in(&tree, lsc(), words, &scratch.0);
        assert!(
            out.status.success() && error_line(&out).is_none(),
            "lsc {} builds and passes a package that declares fs.read and fs.write, not fs\n{}",
            words.join(" "),
            shown(&out)
        );
    }
    let written = std::fs::read_to_string(tree.join("parts/written.txt")).unwrap_or_default();
    assert_eq!(written, "written\n", "the test of fs.write wrote its file");
    let both = std::fs::read_to_string(tree.join("parts/both.txt")).unwrap_or_default();
    assert_eq!(both, "both\n", "the test of fs.read and fs.write wrote its file");

    // On node too, where the program's own checks read the parts `main`
    // lists (js.lsc, `$grantRoots`, `$fsCanRead` and `$fsCanWrite`): they
    // must let each test do what the checker let it.
    if node_available() {
        std::fs::remove_file(tree.join("parts/written.txt")).unwrap();
        let script = scratch.0.join("parts-tests.mjs");
        let script = script.to_str().unwrap();
        let out = run_in(&tree, lsc(), &["--target", "node", "--tests", "parts", "-o", script], &scratch.0);
        assert!(
            out.status.success() && error_line(&out).is_none(),
            "lsc --target node --tests parts builds\n{}",
            shown(&out)
        );
        let ran = Command::new("node").arg(script).current_dir(&tree).stdin(Stdio::null()).checked_output();
        assert!(ran.status.success(), "node runs the tests of fs.read and fs.write\n{}", shown(&ran));
        let written = std::fs::read_to_string(tree.join("parts/written.txt")).unwrap_or_default();
        assert_eq!(written, "written\n", "the test of fs.write wrote its file on node");
    }

    package(&tree, "whole", "args, fs, log");
    write(
        &tree,
        "whole/files.test.lsc",
        &format!(
            "{SAME}it \"reads with fs whole\" [fs]:\n  text <= noted(\"whole/kept.txt\")\n  same(\"whole/kept.txt\", text!, \"kept\\n\")!\n\nit \"names fs and fs.read\" [fs, fs.read]:\n  text <= noted(\"whole/kept.txt\")\n  same(\"whole/kept.txt\", text!, \"kept\\n\")!\n\ndescribe \"fs whole\" [fs]:\n  it \"and fs.read inside\" [fs.read]:\n    text <= noted(\"whole/kept.txt\")\n    same(\"whole/kept.txt\", text!, \"kept\\n\")!\n\nit \"reads with fs.read\" [fs.read]:\n  text <= noted(\"whole/kept.txt\")\n  same(\"whole/kept.txt\", text!, \"kept\\n\")!\n"
        ),
    );
    for words in [&["check", "--tests", "whole"][..], &["test", "whole"][..]] {
        let out = run_in(&tree, lsc(), words, &scratch.0);
        assert!(
            out.status.success() && error_line(&out).is_none(),
            "lsc {} builds and passes a package that declares fs\n{}",
            words.join(" "),
            shown(&out)
        );
    }

    // A test that names `fs` whole, in a package that declares only its
    // parts, is still refused: `main` holds no more than the tests name,
    // and they no more than the package declares.
    package(&tree, "narrow", "args, fs.read, fs.write, log");
    write(
        &tree,
        "narrow/files.test.lsc",
        &format!(
            "{SAME}it \"asks for fs whole\" [fs]:\n  text <= noted(\"narrow/kept.txt\")\n  same(\"narrow/kept.txt\", text!, \"kept\\n\")!\n"
        ),
    );
    let out = run_in(&tree, lsc(), &["check", "--tests", "narrow"], &scratch.0);
    let all = text(&out.stdout) + &text(&out.stderr);
    assert!(
        !out.status.success()
            && all.contains("uses `fs` in")
            && all.contains("which its package.lsc does not declare: add `fs` to capabilities"),
        "lsc check --tests narrow refuses a test of fs whole\n{}",
        shown(&out)
    );
}

/// A package's test build holds the package's own functions to its
/// package.lsc, and not the runner lsc writes from line 2^30 down, whose
/// `args` and `log` are lsc's (packages.lsc, `checkDeclared`). So a
/// package that declares no capability builds and runs its tests, where
/// the runner's `log` was refused in `test$failed`. A test still gets no
/// more than its package declares, and is refused at its `it`.
#[test]
fn a_packages_tests_need_no_capability_for_the_runner_lsc_writes() {
    let scratch = fresh("bare");
    let tree = scratch.0.join("tree");
    write(&tree, "bare/package.lsc", "Package(\n  name: \"parts/bare\"\n  version: \"0.1.0\"\n)\n");
    write(&tree, "bare/text.lsc", "pub fn twice(s: str) -> str:\n  s + s\n");
    write(
        &tree,
        "bare/text.test.lsc",
        &format!("{SAME}it \"doubles\":\n  same(\"twice\", twice(\"a\"), \"aa\")!\n"),
    );
    for words in [&["check", "--tests", "bare"][..], &["test", "bare"][..]] {
        let out = run_in(&tree, lsc(), words, &scratch.0);
        assert!(
            out.status.success() && error_line(&out).is_none(),
            "lsc {} builds and passes a package that declares no capability\n{}",
            words.join(" "),
            shown(&out)
        );
    }

    // A failing test fails the run, which the runner reports with its
    // `log`.
    write(
        &tree,
        "bare/text.test.lsc",
        &format!("{SAME}it \"doubles\":\n  same(\"twice\", twice(\"a\"), \"a\")!\n"),
    );
    let out = run_in(&tree, lsc(), &["test", "bare"], &scratch.0);
    let all = text(&out.stdout) + &text(&out.stderr);
    assert!(
        out.status.code() == Some(1) && all.contains("twice: expected a, got aa"),
        "lsc test bare runs the test and reports its failure\n{}",
        shown(&out)
    );

    // A test that names `log`, which the package does not declare.
    write(&tree, "bare/text.test.lsc", "it \"says\" [log]:\n  log(\"hi\")\n");
    let out = run_in(&tree, lsc(), &["check", "--tests", "bare"], &scratch.0);
    let all = text(&out.stdout) + &text(&out.stderr);
    let first = error_line(&out).unwrap_or_default();
    assert!(
        !out.status.success()
            && first.starts_with("bare/text.test.lsc:1:")
            && all.contains("uses `log` in")
            && all.contains("which its package.lsc does not declare: add `log` to capabilities"),
        "lsc check --tests bare refuses a test of log at its `it`\n{}",
        shown(&out)
    );
}

/// A test build takes no `--grant` in any form: lsc writes its
/// `main` (launch_grants.lsc, `launchGrantsMainless`). `check --tests` and
/// `build --tests` refused one already; lsc2's own build form refuses it
/// too, since that `main` now holds the parts its tests name
/// (`testMainCapabilities`), so a grant of `fs` that it once took would be
/// wider than its `fs.read`. Without a
/// grant the same build goes on.
#[test]
fn a_tests_build_takes_no_grant_in_any_form() {
    let scratch = fresh("grants");
    let tree = scratch.0.join("tree");
    write(
        &tree,
        "loose/files.lsc",
        "fn noted[fs.read](path: str) -> str | IoError:\n  text <= fs.readTextStrict(path)\n  text\n",
    );
    write(&tree, "loose/kept.txt", "kept\n");
    write(
        &tree,
        "loose/files.test.lsc",
        &format!(
            "{SAME}it \"reads a file\" [fs.read]:\n  text <= noted(\"loose/kept.txt\")\n  same(\"loose/kept.txt\", text!, \"kept\\n\")!\n"
        ),
    );
    let built = scratch.0.join("loose-tests");
    let built = built.to_str().unwrap();
    let refusal =
        "`--grant` grants a program's `main`: `--tests` checks or builds no `main` of the program's own";
    let root: &[&str] = &["--grant", "args", "--grant", "log", "--grant", "fs"];
    let part: &[&str] = &["--grant", "args", "--grant", "log", "--grant", "fs.read"];
    for grants in [root, part] {
        let mut direct = vec!["--tests"];
        direct.extend_from_slice(grants);
        direct.extend_from_slice(&["loose", "-o", built]);
        let mut build = vec!["build", "--tests"];
        build.extend_from_slice(grants);
        build.extend_from_slice(&["loose", "-o", built]);
        let mut check = vec!["check", "--tests"];
        check.extend_from_slice(grants);
        check.push("loose");
        for words in [direct, build, check] {
            let out = run_in(&tree, lsc(), &words, &scratch.0);
            let all = text(&out.stdout) + &text(&out.stderr);
            assert!(
                !out.status.success() && all.contains(refusal),
                "lsc {} refuses the grants of a test build\n{}",
                words.join(" "),
                shown(&out)
            );
        }
    }
    let out = run_in(&tree, lsc(), &["--tests", "loose", "-o", built], &scratch.0);
    assert!(
        out.status.success() && error_line(&out).is_none(),
        "lsc --tests loose -o builds with no grant\n{}",
        shown(&out)
    );
}

/// `lsc check --grant` refuses a target a file's name marks, as it refuses
/// `--target`: `.script.lsc` and `.dom.lsc` set the target only
/// after the `--target` check, so the grant check reads the marked target
/// too (check_tool.lsc, `launchGrantsMarkedRefusal`).
#[test]
fn check_refuses_a_grant_for_a_marked_target() {
    let scratch = fresh("grant-marked");
    let tree = scratch.0.join("tree");
    write(&tree, "page.dom.lsc", "fn main[log]():\n  log(\"hi\")\n");
    write(&tree, "tool.script.lsc", "fn main[log]():\n  log(\"hi\")\n");
    for (file, target) in [("page.dom.lsc", "dom"), ("tool.script.lsc", "script")] {
        let out = run_in(&tree, lsc(), &["check", "--grant", "log", file], &scratch.0);
        let all = text(&out.stdout) + &text(&out.stderr);
        let want = format!(
            "`--grant` holds a native program so far: these files build for `{target}` by their names (.{target}.lsc)"
        );
        assert!(
            !out.status.success() && all.contains(&want),
            "lsc check --grant log {} is refused\n{}",
            file,
            shown(&out)
        );
    }
}

/// A test block in a plain file of an imported folder: lsc refuses it in
/// every build (`testFileRules`).
#[test]
fn a_test_block_in_an_imported_folder_is_refused() {
    let scratch = fresh("imported_block");
    let tree = scratch.0.join("tree");
    write(&tree, "app/main.lsc", "import util\n\nfn main[log]():\n  log(util.twice(2).text())\n");
    write(&tree, "app/util/u.lsc", "fn twice(n: int in 0..100) -> int:\n  n * 2\n\nit \"inside\": pass\n");
    let expected = "app/util/u.lsc:4:1: error: a `describe` or `it` block goes in a test file";
    for args in [&["check", "--dev", "app"][..], &["check", "--dev", "--tests", "app"][..]] {
        let out = run_in(&tree, lsc(), args, &scratch.0);
        let line = error_line(&out).unwrap_or_default();
        assert!(line.starts_with(expected), "lsc {args:?}: {line}\n{}", shown(&out));
    }
}
