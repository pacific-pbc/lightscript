//! `LSC_REBUILD_STEPS` (compiler/lsc2/rebuild_steps.lsc): after the build,
//! each step's edits are made and the program is built again in the same
//! process from the last build's link, which the link patch takes where it
//! may (compiler/lsc2/link_patch.lsc). Under `LSC_LINK_PATCH=verify` every
//! patch is checked against a full link.
//!
//! 1. A body edit of an imported module patches, and so does going back;
//!    a new function links in full, with its reason. The executable `-o`
//!    writes is the last step's program.
//! 2. A step whose build fails ends the build with that failure.
//! 3. A step adds a file in a new folder, and a later one removes it.
//! 4. A list line that is neither `M` nor `D` ends the build, and a
//!    missing file for an `M` line ends it with that file's name.
//! 5. A patched step that spells `String` is refused, as a cold build is.

#[path = "support/comments.rs"]
mod comments;
#[path = "support/docstrings.rs"]
mod docstrings;
#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2_unbound as lsc2;

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-rebuild-steps")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn util(greeting: &str, extra: &str) -> String {
    format!("pub fn greeting() -> str:\n  \"{greeting}\"\n{extra}")
}

fn program(directory: &Path) {
    std::fs::write(
        directory.join("main.lsc"),
        "import util\n\nfn main[log]():\n  _ <= log.out(util.greeting())\n",
    )
    .unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("hello", "")).unwrap();
}

/// Step `i` in `steps`: `util/util.lsc` written as `text`.
fn step(steps: &Path, i: usize, text: &str) {
    let folder = steps.join(i.to_string());
    std::fs::create_dir_all(folder.join("f/util")).unwrap();
    std::fs::write(folder.join("list"), "M util/util.lsc\n").unwrap();
    std::fs::write(folder.join("f/util/util.lsc"), text).unwrap();
}

/// `lsc2 build main.lsc -o out` in `directory` with the steps in `steps`
/// and every patch verified.
fn build_steps(directory: &Path, steps: &Path) -> Output {
    Command::new(lsc2())
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_REBUILD_STEPS", steps)
        .env("LSC_LINK_PATCH", "verify")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LINK_CACHE")
        .args(["build", "main.lsc", "-o", "out"])
        .checked_output()
}

#[test]
fn each_step_patches_or_links_in_full_and_says_which() {
    let directory = scratch("steps");
    program(&directory);
    let steps = directory.join("steps");
    step(&steps, 0, &util("hello again", ""));
    step(&steps, 1, &util("hello", ""));
    step(&steps, 2, &util("goodbye", "\npub fn more() -> int:\n  1\n"));
    let built = build_steps(&directory, &steps);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(err.lines().any(|l| l == "lsc build: step 0: patched"), "step 0 did not patch: {err}");
    assert!(err.lines().any(|l| l == "lsc build: step 1: patched"), "step 1 did not patch: {err}");
    assert!(
        err.lines().any(|l| l == "lsc build: step 2: linked in full: its items changed"),
        "step 2 did not link in full for its items: {err}"
    );
    assert!(!err.lines().any(|l| l.starts_with("lsc build: step 3")), "a step past the last ran: {err}");
    let ran = Command::new(directory.join("out")).checked_output();
    assert!(ran.status.success());
    assert_eq!(text(&ran.stdout), "goodbye\n", "-o does not hold the last step's program");
}

#[test]
fn a_step_that_does_not_build_ends_the_build() {
    let directory = scratch("fails");
    program(&directory);
    let steps = directory.join("steps");
    step(&steps, 0, "pub fn greeting() -> str:\n  1\n");
    step(&steps, 1, &util("never", ""));
    let built = build_steps(&directory, &steps);
    let err = text(&built.stderr);
    assert!(!built.status.success(), "a step that does not build passed: {err}");
    assert!(err.lines().any(|l| l.starts_with("lsc build: step 0: failed: ")), "no failed step: {err}");
    assert!(!err.lines().any(|l| l.starts_with("lsc build: step 1")), "a step after the failure ran: {err}");
}

/// The str flag day's error on a patched link: a step
/// whose only change is a body that now spells `String` takes the link
/// patch, which skips the full link's checks, so it must be refused there
/// too, as a cold build refuses it. No `LSC_LINK_PATCH=verify` here: verify
/// links in full beside the patch and would catch it on its own.
#[test]
fn a_patched_step_that_spells_string_is_refused() {
    let directory = scratch("string-patched");
    program(&directory);
    let steps = directory.join("steps");
    step(&steps, 0, &util("hello again", ""));
    // The old name is joined from two halves so the flag day's rewrite,
    // which rewrites `String` in this file's literals, leaves it standing.
    let old = ["Str", "ing"].concat();
    step(&steps, 1, &format!("pub fn greeting() -> str:\n  let s: {old} = \"hi\"\n  s\n"));
    let built = Command::new(lsc2())
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_REBUILD_STEPS", &steps)
        .env_remove("LSC_LINK_PATCH")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LINK_CACHE")
        .args(["build", "main.lsc", "-o", "out"])
        .checked_output();
    let err = text(&built.stderr);
    assert!(err.lines().any(|l| l == "lsc build: step 0: patched"), "step 0 did not patch: {err}");
    assert!(!built.status.success(), "a patched step that spells `String` built: {err}");
    assert!(err.contains("`String` is spelled `str` now"), "not the str flag day's error: {err}");
}

#[test]
fn a_step_adds_a_file_in_a_new_folder_and_a_later_one_removes_it() {
    let directory = scratch("add-remove");
    program(&directory);
    let steps = directory.join("steps");
    let added = steps.join("0");
    std::fs::create_dir_all(added.join("f/extra/deep")).unwrap();
    std::fs::write(added.join("list"), "M extra/deep/note.txt\n").unwrap();
    std::fs::write(added.join("f/extra/deep/note.txt"), "a note\n").unwrap();
    let removed = steps.join("1");
    std::fs::create_dir_all(&removed).unwrap();
    std::fs::write(removed.join("list"), "D extra/deep/note.txt\n").unwrap();
    let built = build_steps(&directory, &steps);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(err.lines().any(|l| l.starts_with("lsc build: step 0: ")), "step 0 did not run: {err}");
    assert!(err.lines().any(|l| l.starts_with("lsc build: step 1: ")), "step 1 did not run: {err}");
    assert!(directory.join("extra/deep").is_dir(), "step 0 made no folder");
    assert!(!directory.join("extra/deep/note.txt").exists(), "step 1 did not remove the file");
}

#[test]
fn a_list_line_that_is_neither_m_nor_d_ends_the_build() {
    let directory = scratch("bad-line");
    program(&directory);
    let steps = directory.join("steps");
    std::fs::create_dir_all(steps.join("0")).unwrap();
    std::fs::write(steps.join("0/list"), "X util/util.lsc\n").unwrap();
    let built = build_steps(&directory, &steps);
    let err = text(&built.stderr);
    assert!(!built.status.success(), "an unknown list line passed: {err}");
    assert!(err.contains("X util/util.lsc"), "the error does not name the line: {err}");
    assert!(!err.lines().any(|l| l.starts_with("lsc build: step 0")), "the step built: {err}");
}

#[test]
fn a_missing_file_for_an_m_line_is_named() {
    let directory = scratch("missing-file");
    program(&directory);
    let steps = directory.join("steps");
    std::fs::create_dir_all(steps.join("0")).unwrap();
    std::fs::write(steps.join("0/list"), "M util/gone.lsc\n").unwrap();
    let built = build_steps(&directory, &steps);
    let err = text(&built.stderr);
    assert!(!built.status.success(), "a missing step file passed: {err}");
    assert!(err.contains("0/f/util/gone.lsc"), "the error does not name the file: {err}");
}
