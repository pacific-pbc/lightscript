//! `lsc fix` where one site cannot be placed: the edits
//! that place are written, each site it reports is listed as `file:line:col: not
//! repaired: why`, the run exits 1, and no help promises an edit that does
//! not place. A later fix places the `catch` whose fallback is on the next line,
//! the one construct that was known not to place, so those cases drive a
//! test seam and live in compiler/lsc2/fix_unplaced.test.lsc (`lsc test
//! compiler/lsc2`). The seam is a parameter of `fixTool` that `main.lsc`
//! never passes, so what is tested here is the release binary: it places
//! every site it can, and no input of the command line marks one
//! unplaceable.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding each of `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-partial")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, source) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    }
    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// The lines of `output` that list a site left.
fn left_sites(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .chain(text(&output.stdout).lines())
        .filter(|line| line.contains(": not repaired: "))
        .map(str::to_string)
        .collect()
}

/// A 16-line repro from a sweep: the `catch` at 7:21 has its fallback
/// on the next line, the `is` at 12:8 places.
const REPRO: &str = "import lsc/json\n\nstruct A:\n  x: str\n\nfn f(a: A) -> str:\n  json.encode<A>(a) catch\n  \"\"\n\nfn g(a: A) -> str:\n  t = json.encode<A>(a)\n  if t is json.JsonError: return \"\"\n  t\n\nfn main[log]():\n  _ <= log.out(f(A(x: \"1\")) + g(A(x: \"2\")))\n";

/// The release binary places both sites of the repro: nothing is left,
/// nothing is listed, exit 0, and a second run changes nothing. No
/// environment variable or flag turns the seam on.
#[test]
fn the_release_binary_places_both_sites_of_the_repro() {
    let dir = workspace("repro", &[("main.lsc", REPRO)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stderr) + &text(&fixed.stdout);
    assert_eq!(fixed.status.code(), Some(0), "{said}");
    assert!(left_sites(&fixed).is_empty(), "{said}");
    assert!(!said.contains("does not support"), "{said}");
    let written = read(&dir, "main.lsc");
    assert!(!written.contains("catch") && !written.contains("JsonError"), "{written}");
    let again = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stderr));
    assert_eq!(read(&dir, "main.lsc"), written);
    for (name, value) in
        [("LSC_FIX_UNPLACEABLE", "catch"), ("LSC_FIX_TEST_UNPLACEABLE", "`catch` replaces an error")]
    {
        let seeded = workspace("seeded", &[("main.lsc", REPRO)]);
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&seeded)
            .args(["fix", "main.lsc"])
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_CHECK_CACHE", "off")
            .env("LSC_FIX", "off")
            .env("LSC_FIX_LOG", "off")
            .env(name, value)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        assert!(!read(&seeded, "main.lsc").contains("catch"));
    }
}

/// The check's help says `lsc fix` makes the edit at both sites, which
/// both place. Since the sure-encode bridge ended (on main, in phase 4 of the encode-bridge change) each
/// is an error again and the check lists the first one: the `catch` of the
/// repro, and the dead test alone in a program of its own.
#[test]
fn the_help_promises_both_edits() {
    let dir = workspace("promise", &[("main.lsc", REPRO)]);
    let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    let said = text(&check.stderr);
    let catch = said.split("main.lsc:7:21: ").nth(1).expect(&said);
    assert!(catch.contains("`lsc fix <file>` does it"), "{said}");
    let alone = "import lsc/json\n\nstruct A:\n  x: str\n\nfn g(a: A) -> str:\n  t = json.encode<A>(a)\n  if t is json.JsonError: return \"\"\n  t\n\nfn main[log]():\n  _ <= log.out(g(A(x: \"2\")))\n";
    let dir = workspace("promise-is", &[("main.lsc", alone)]);
    let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    let said = text(&check.stderr);
    let is = said.split("main.lsc:8:8: ").nth(1).expect(&said);
    assert!(is.contains("`lsc fix <file>` takes the test out"), "{said}");
}

/// `--errors-only`, which a build's own fix runs, makes only the edits the
/// errors ask for. On main since the bridge ended both sites of the repro
/// are errors: it repairs the needless `catch`, leaves the dead test (its
/// repair is a full `lsc fix`'s), says so, and exits 1.
#[test]
fn errors_only_repairs_the_catch_and_leaves_the_dead_test_as_an_error() {
    let dir = workspace("errors-only", &[("main.lsc", REPRO)]);
    let fixed = lsc(&dir, &["fix", "--errors-only", "main.lsc"]);
    let said = text(&fixed.stderr) + &text(&fixed.stdout);
    assert_eq!(fixed.status.code(), Some(1), "{said}");
    assert!(said.contains("this test is never true"), "{said}");
    let written = read(&dir, "main.lsc");
    assert!(!written.contains("catch"), "{written}");
    assert!(written.contains("if t is json.JsonError"), "{written}");
}

/// A restart script's shape (from a stdlib sweep): `if c: <encode> catch <x>
/// else: <y>`. The sweep's 2e058cb3 build took the `else` with the
/// fallback; the later fix stops the fallback at the `else`, so the program still
/// checks and runs.
#[test]
fn a_catch_inside_an_if_keeps_its_else() {
    let source = "import lsc/json\n\nstruct A:\n  x: str\n\nfn render(a: A, as_json: bool) -> str:\n  if as_json: json.encode<A>(a) catch a.x else: a.x\n\nfn main[log]():\n  _ <= log.out(render(A(x: \"1\"), true) + render(A(x: \"2\"), false))\n";
    let dir = workspace("catch-else", &[("main.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stderr) + &text(&fixed.stdout);
    assert_eq!(fixed.status.code(), Some(0), "{said}");
    let written = read(&dir, "main.lsc");
    assert!(written.contains("else: a.x") && !written.contains("catch"), "{written}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert_eq!(check.status.code(), Some(0), "{written}\n{}", text(&check.stderr));
}

/// The sweep's 33 programs (a sweep at e4452ed8): a
/// one-line `if t is <json.JsonError or String>: "[]" else: t` as a
/// function's tail. The dead-test repair at 0aea64cb took the `else` and
/// left `unit` where `str` was wanted ("expected `str`, found `unit`",
/// in CI's security verdict code). A later fix settles the shape. Whatever
/// `lsc fix` does with it, the program has no error `lsc check` did not
/// already give it, and a second run changes nothing.
#[test]
fn a_one_line_dead_test_with_an_else_as_a_tail_adds_no_error() {
    let source = "import lsc/json\n\nstruct A:\n  x: str\n\nfn tail(a: A) -> str:\n  t = json.encode<A>(a)\n  if t is json.JsonError: \"[]\" else: t\n\nfn tail_str(a: A) -> str:\n  t = json.encode<A>(a)\n  if t is str: t else: \"[]\"\n\nfn main[log]():\n  _ <= log.out(tail(A(x: \"1\")) + tail_str(A(x: \"2\")))\n";
    let dir = workspace("tail-else", &[("main.lsc", source)]);
    let errors = |output: &Output| text(&output.stderr).lines().filter(|l| l.contains(": error: ")).count();
    let before = errors(&lsc(&dir, &["check", "--no-fix", "main.lsc"]));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stderr) + &text(&fixed.stdout);
    assert!(!said.contains("expected `str`, found `unit`"), "{said}");
    let written = read(&dir, "main.lsc");
    let after = errors(&lsc(&dir, &["check", "--no-fix", "main.lsc"]));
    assert!(after <= before, "{before} errors before, {after} after:\n{written}\n{said}");
    let again = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(read(&dir, "main.lsc"), written, "{}", text(&again.stderr));
}
