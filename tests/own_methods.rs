//! The maintainers' Q3 (option 3D) for the programs main's ruling 1 kept: a
//! built-in method always wins over the program's own function of its
//! name (src/check/own_methods.rs). A method call `x.name(...)` that
//! called the program's own function `name`, which takes `x` first, as it
//! did before the stdlib added the method (S2-06 to S2-15, and lsc/time's
//! S2-13), is now an error that says so, never a silent switch to the
//! built-in; `lsc migrate` writes each as a plain call `name(x, ...)`, which
//! prints what the method call printed before. Where the function does not
//! take `x`, the call is the built-in method's, with no error. Each program
//! in tests/own_methods/ prints its `// expect:` lines, natively and on
//! node. tests/compiler_lsc2_n7.rs holds lsc2's checker to the same
//! verdicts.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one build, never reused. It holds a `.git`, as
/// tests/migrate.rs's projects do, so that `lsc migrate` looks for no
/// record above it: under cargo's default target dir it is inside this
/// checkout, whose own lightscript.migrated would make the code new.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("own_methods")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

/// The program's `// expect:` lines.
fn expected(source: &str) -> String {
    source
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// A copy of the directory `from` in `to`, every file at any depth.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The program at `path`, in a fresh copy of tests/own_methods/. With
/// `fixed`, `lsc check` first refuses it with the Q3 error, and `lsc
/// migrate`, for code written for an lsc of Oct 13 2026, rewrites it. Then it builds natively and, when node is on PATH, for
/// node, and prints its `// expect:` lines on both, with no warning.
fn prints_its_expect_lines(path: &str, fixed: bool) {
    let name = path.replace(['/', '.'], "_");
    let dir = fresh(&name);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/own_methods"), &dir.join("src"));
    let src = dir.join("src").join(path);
    let source = std::fs::read_to_string(&src).unwrap();
    let want = expected(&source);
    assert!(want.lines().count() >= 3, "{path}: only {} expect lines", want.lines().count());
    let checked = lsc(&["check", "--dev", src.to_str().unwrap()]);
    if fixed {
        assert!(!checked.status.success(), "{path}: checks with no error");
        assert!(
            text(&checked.stderr).contains(", which takes this receiver too"),
            "{path}: {}",
            text(&checked.stderr)
        );
        let out = lsc(&["migrate", "--from", "2026-10-13", src.to_str().unwrap()]);
        assert!(out.status.success(), "{path}: lsc migrate: {}", text(&out.stderr));
        let checked = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(checked.status.success(), "{path}: after lsc migrate: {}", text(&checked.stderr));
    } else {
        assert!(checked.status.success(), "{path}: {}", text(&checked.stderr));
    }
    let native = dir.join(&name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{path}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{path}: native build warns: {}", text(&out.stderr));
    let run = Command::new(&native).output().unwrap();
    assert!(run.status.success(), "{path}: native run: {}", text(&run.stderr));
    assert_eq!(text(&run.stdout), want, "{path}: native");
    if node_available() {
        let script = dir.join(format!("{name}.mjs"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "{path}: node build: {}", text(&out.stderr));
        assert!(!text(&out.stderr).contains("warning"), "{path}: node build warns: {}", text(&out.stderr));
        let run = Command::new("node").arg(&script).output().unwrap();
        assert!(run.status.success(), "{path}: node run: {}", text(&run.stderr));
        assert_eq!(text(&run.stdout), want, "{path}: node");
    }
}

/// An own function of a built-in method's name that does not take the
/// receiver leaves the built-in method, with no error.
#[test]
fn an_own_function_that_does_not_take_the_receiver_leaves_the_method() {
    prints_its_expect_lines("leaves.lsc", false);
}

/// A module's own function that does not take the receiver leaves the
/// built-in method beside rest parameters, in the root and in the module:
/// each call of a rest parameter keeps its own arguments.
#[test]
fn a_method_left_to_the_built_in_beside_rest_parameters() {
    prints_its_expect_lines("rest/main.lsc", false);
}
