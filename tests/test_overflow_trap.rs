//! The overflow-in-test-programs design (Option 3): in a test program's own files
//! (`test_*.lsc`, `test-*.lsc`, `*.test.lsc`), an `int` `+`, `-`
//! or `*` the checker can't prove traps at run time instead of failing the
//! check, outside `lsc build` and a prod `lsc run`
//! (compiler/lsc2/test_traps.lsc). These are the design's tests: the modes,
//! the stop on native and node with a cleanup run, `--no-traps`, an
//! imported module's sum and a file not named as a test.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh folder (its `.git` makes it a project root) holding `files`.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("test-overflow-trap")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    for (path, text) in files {
        let at = directory.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    directory
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

fn node_available() -> bool {
    let found = Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

const SUM: &str =
    "fn later(t0: int) -> int:\n  t0 + 300_000\n\nfn main[log]():\n  _ <= log.out(f'${later(1)}')\n";
const PROOF_ERROR: &str = "error: cannot prove that `+` does not overflow `int`";
const PROD_HELP: &str = "help: this file is a test program: its unproven sums are checked at run time under `lsc check`, `lsc run --dev` and `lsc test`, and a prod build (`lsc build`, `lsc run` without `--dev`) refuses them; run it with `lsc run --dev`";
const WARNING: &str =
    "warning: 1 `+`, `-` or `*` in this test program is checked at run time instead of proved";

/// `lsc check`, with or without `--dev`, passes a test program whose sum
/// it can't prove, with the warning; `lsc run --dev` runs it; `lsc build`
/// and a prod `lsc run` refuse it with today's error (condition 2).
#[test]
fn a_test_program_traps_where_it_cannot_ship_and_is_refused_where_it_can() {
    for name in ["test_sum.lsc", "test-sum.lsc", "sum.test.lsc"] {
        let dir = project(&format!("modes-{name}"), &[(name, SUM)]);
        for args in [vec!["check", name], vec!["check", "--dev", name]] {
            let out = lsc(&dir, &args);
            let err = text(&out.stderr);
            assert!(out.status.success(), "{name} {args:?}: {err}");
            assert!(err.contains(WARNING), "{name} {args:?}: {err}");
        }
        if name != "sum.test.lsc" {
            let ran = lsc(&dir, &["run", "--dev", name]);
            assert!(ran.status.success(), "{name}: {}", text(&ran.stderr));
            assert_eq!(text(&ran.stdout), "300001\n", "{name}");
        }
        // Refused, with the help line that says `--dev` runs it.
        let built = lsc(&dir, &["build", name, "-o", "out"]);
        assert!(!built.status.success(), "{name}: lsc build passed");
        assert!(text(&built.stderr).contains(PROOF_ERROR), "{name}: {}", text(&built.stderr));
        assert!(text(&built.stderr).contains(PROD_HELP), "{name}: {}", text(&built.stderr));
        let prod = lsc(&dir, &["run", name]);
        assert!(!prod.status.success(), "{name}: prod lsc run passed");
        assert!(text(&prod.stderr).contains(PROOF_ERROR), "{name}: {}", text(&prod.stderr));
        assert!(text(&prod.stderr).contains(PROD_HELP), "{name}: {}", text(&prod.stderr));
    }
}

/// A file under a `tests/` folder is not a test program's file by its
/// folder alone: this repo's tests/help fixtures expect their overflow
/// errors.
#[test]
fn a_file_under_tests_keeps_its_error_unless_named_as_a_test() {
    let dir = project("under-tests", &[("tests/sum.lsc", SUM)]);
    let out = lsc(&dir, &["check", "tests/sum.lsc"]);
    assert!(!out.status.success(), "it passed");
    assert!(text(&out.stderr).contains(PROOF_ERROR), "{}", text(&out.stderr));
}

/// The same source named as a program keeps its error in every mode
/// (criterion 3).
#[test]
fn a_program_not_named_as_a_test_keeps_its_error() {
    let dir = project("not-a-test", &[("main.lsc", SUM)]);
    for args in
        [vec!["check", "main.lsc"], vec!["check", "--dev", "main.lsc"], vec!["run", "--dev", "main.lsc"]]
    {
        let out = lsc(&dir, &args);
        assert!(!out.status.success(), "{args:?} passed");
        assert!(text(&out.stderr).contains(PROOF_ERROR), "{args:?}: {}", text(&out.stderr));
    }
}

/// A test program's imported module keeps its proof, even under `--dev`
/// (condition 1).
#[test]
fn an_imported_module_keeps_its_proof_in_every_mode() {
    let dir = project(
        "imported",
        &[
            ("test_main.lsc", "import core\n\nfn main[log]():\n  _ <= log.out(f'${core.later(1)}')\n"),
            ("core/core.lsc", "pub fn later(t0: int) -> int:\n  t0 + 300_000\n"),
        ],
    );
    for args in [
        vec!["check", "test_main.lsc"],
        vec!["check", "--dev", "test_main.lsc"],
        vec!["run", "--dev", "test_main.lsc"],
        vec!["run", "test_main.lsc"],
    ] {
        let out = lsc(&dir, &args);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{args:?} passed");
        assert!(err.contains(PROOF_ERROR) && err.contains("core.lsc"), "{args:?}: {err}");
        // An imported module's site is no test file's: no help line, in a
        // prod run either.
        assert!(!err.contains(PROD_HELP), "{args:?}: {err}");
    }
}

const STOP: &str = "fn later(t0: int) -> int:\n  t0 + 300_000\n\nfn main[fs, log]():\n  _ <= fs.writeText(\"marker.txt\", \"x\")\n  _ = fs.removeOnExit(\"marker.txt\")\n  _ <= log.out(f'${later(1)}')\n  _ <= log.out(f'${later(9223372036854775000)}')\n  _ <= log.out(\"not reached\")\n";
const STOP_LINE: &str = "lsc: test_stop.lsc:2:6: overflow: `t0 + 300000` is checked at run time because it is in a test program; to prove it instead, write `t0.add(300000, saturate)`";

/// `out` stopped on the overflow: failed (a SIGKILL where `killed` is the
/// program's own status; `lsc run` reports its child's SIGKILL as a
/// failure), with the line, after the first sum's output, and with the
/// cleanup run.
fn assert_stopped(target: &str, dir: &Path, out: &Output, killed: bool) {
    let err = text(&out.stderr);
    assert!(!out.status.success(), "{target}: it passed: {err}");
    if killed {
        assert_eq!(out.status.signal(), Some(9), "{target}: status {:?}: {err}", out.status);
    }
    assert!(err.contains(STOP_LINE), "{target}: {err}");
    assert_eq!(text(&out.stdout), "300001\n", "{target}: {err}");
    assert!(!dir.join("marker.txt").exists(), "{target}: the cleanup did not run");
}

/// An overflow at run time writes the line naming the site and the proof,
/// runs the program's cleanups and stops by SIGKILL, on native
/// (condition 3, criterion 2).
#[test]
fn an_overflow_stops_with_its_line_after_the_cleanups_on_native() {
    let dir = project("stop-native", &[("test_stop.lsc", STOP)]);
    let out = lsc(&dir, &["run", "--dev", "test_stop.lsc"]);
    assert_stopped("native lsc run", &dir, &out, false);
    // The program itself dies of SIGKILL, status 137 from a shell.
    let built = lsc(&dir, &["build", "--dev", "test_stop.lsc", "-o", "stop"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let out = Command::new(dir.join("stop")).current_dir(&dir).output().unwrap();
    assert_stopped("native binary", &dir, &out, true);
}

/// The same on node, through the runtime's `$dieWith`.
#[test]
fn an_overflow_stops_with_its_line_after_the_cleanups_on_node() {
    if !node_available() {
        return;
    }
    let dir = project("stop-node", &[("test_stop.lsc", STOP)]);
    let out = lsc(&dir, &["run", "--dev", "--target", "node", "test_stop.lsc"]);
    assert_stopped("node", &dir, &out, false);
}

/// The stop is the runtime's SIGKILL stop, which `--no-traps` accepts.
#[test]
fn a_no_traps_build_of_a_trapping_test_program_passes() {
    let dir = project("no-traps", &[("test_stop.lsc", STOP)]);
    let out = lsc(&dir, &["build", "--dev", "--no-traps", "test_stop.lsc", "-o", "out"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// A test program that imports a module traps its own sums too: the build
/// path's linked program takes the trap files,
/// on native and node; a prod `lsc run` refuses with the help line, and a
/// program not named as a test gets no help line.
#[test]
fn a_test_program_that_imports_a_module_traps_its_own_sums() {
    let files = [
        (
            "test_imp.lsc",
            "import core\n\nfn later(t0: int) -> int:\n  t0 + 300_000\n\nfn main[log]():\n  _ <= log.out(f'${later(core.one())}')\n",
        ),
        ("core/core.lsc", "pub fn one() -> int:\n  1\n"),
    ];
    let dir = project("imports", &files);
    let checked = lsc(&dir, &["check", "test_imp.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let ran = lsc(&dir, &["run", "--dev", "test_imp.lsc"]);
    assert!(ran.status.success(), "native: {}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "300001\n");
    if node_available() {
        let node = lsc(&dir, &["run", "--dev", "--target", "node", "test_imp.lsc"]);
        assert!(node.status.success(), "node: {}", text(&node.stderr));
        assert_eq!(text(&node.stdout), "300001\n");
    }
    let prod = lsc(&dir, &["run", "test_imp.lsc"]);
    assert!(!prod.status.success(), "prod lsc run passed");
    assert!(text(&prod.stderr).contains(PROD_HELP), "{}", text(&prod.stderr));
    // A program not named as a test, in a prod run: the error and no help
    // line.
    let plain = project("imports-main", &[("main.lsc", files[0].1), files[1]]);
    let refused = lsc(&plain, &["run", "main.lsc"]);
    assert!(!refused.status.success(), "main.lsc ran");
    assert!(text(&refused.stderr).contains(PROOF_ERROR), "{}", text(&refused.stderr));
    assert!(!text(&refused.stderr).contains(PROD_HELP), "{}", text(&refused.stderr));
}

/// A node run without `--dev` is a build that can ship: it refuses a test
/// file's unproven sum with the help line, as a native prod run does, and
/// `--dev` traps it.
#[test]
fn a_node_run_without_dev_refuses_a_test_programs_sum() {
    if !node_available() {
        return;
    }
    let dir = project("node-prod", &[("test_sum.lsc", SUM)]);
    let prod = lsc(&dir, &["run", "--target", "node", "test_sum.lsc"]);
    let err = text(&prod.stderr);
    assert!(!prod.status.success(), "node prod run passed: {err}");
    assert!(err.contains(PROOF_ERROR) && err.contains(PROD_HELP), "{err}");
    let dev = lsc(&dir, &["run", "--dev", "--target", "node", "test_sum.lsc"]);
    assert!(dev.status.success(), "{}", text(&dev.stderr));
    assert_eq!(text(&dev.stdout), "300001\n");
}

/// Only `int`'s `+`, `-` and `*` trap: another width keeps its error in a
/// test file too.
#[test]
fn another_width_keeps_its_error_in_a_test_file() {
    let source =
        "fn later(t0: int32) -> int32:\n  t0 + 300_000\n\nfn main[log]():\n  _ <= log.out(f'${later(1)}')\n";
    let dir = project("width", &[("test_width.lsc", source)]);
    let out = lsc(&dir, &["check", "test_width.lsc"]);
    let err = text(&out.stderr);
    assert!(!out.status.success(), "it passed: {err}");
    assert!(err.contains("cannot prove that `+` does not overflow `int32`"), "{err}");
}

/// `lsc test` runs a test program whose sum it can't prove, on native and
/// node: its build traps the sum rather than refusing it (tester.lsc
/// passes `--dev` to a node test's build).
#[test]
fn lsc_test_runs_a_test_program_whose_sum_traps() {
    let dir = project("lsc-test", &[("test_sum.lsc", SUM)]);
    let native = lsc(&dir, &["test", "test_sum.lsc"]);
    assert!(native.status.success(), "native: {}{}", text(&native.stdout), text(&native.stderr));
    if node_available() {
        let node = lsc(&dir, &["test", "--target", "node", "test_sum.lsc"]);
        assert!(node.status.success(), "node: {}{}", text(&node.stdout), text(&node.stderr));
    }
}
