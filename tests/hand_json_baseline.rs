//! LightScript's own baseline of hand-built JSON sites (the hand-json baseline design):
//! `lsc-baselines.txt` at the repo's
//! root holds each file's count, and `lsc fix --write-baseline hand-json --check`
//! fails on a line for a file that is gone, is a test or fixture, or
//! counts more sites than the tree has, so a sweep lowers its count in the
//! same change. `lsc check` itself (with `LSC_HAND_JSON=on`, merged-compile's
//! check script) fails a file with more sites than its line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::Path;
use std::process::Command;

#[test]
fn the_baseline_matches_the_tree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(root)
        .args(["fix", "--write-baseline", "hand-json", "--check"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc-baselines.txt is out of date: run `lsc fix --write-baseline hand-json` at the repo's root\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A `--baselines` file that is a link, as Bazel's runfiles give one: the
/// folder it is given in is its root, not the folder its link points into,
/// so `--check` from that folder, where `.` resolves to the folder itself,
/// is not refused as "outside the folder of the given lsc-baselines.txt"
/// (a Bazel baselines test, at a5d2f1ad). The source
/// tree's own check, from the real folder, still passes.
#[test]
fn a_linked_baselines_file_keeps_the_folder_it_is_given_in() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let source = base.join("source");
    let runfiles = base.join("runfiles");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&runfiles).unwrap();
    std::fs::write(source.join("main.lsc"), "fn main() -> null:\n  null\n").unwrap();
    // A file with no sites needs no line: an empty baseline is the tree's.
    std::fs::write(source.join("lsc-baselines.txt"), "").unwrap();
    let control = Command::new(lsc_test_compiler::path())
        .current_dir(&source)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines", "lsc-baselines.txt", "."])
        .output()
        .unwrap();
    assert!(
        control.status.success(),
        "check in the source folder: {}{}",
        String::from_utf8_lossy(&control.stdout),
        String::from_utf8_lossy(&control.stderr)
    );
    for name in ["lsc-baselines.txt", "main.lsc"] {
        std::os::unix::fs::symlink(source.join(name), runfiles.join(name)).unwrap();
    }
    let given = runfiles.join("lsc-baselines.txt");
    let checked = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&checked.stdout), String::from_utf8_lossy(&checked.stderr));
    assert!(!said.contains("is outside the folder of the given"), "{said}");
    assert!(checked.status.success(), "check from the linked folder: {said}");

    // The linked tree is judged, not skipped: a line above main.lsc's sites
    // (it has none) fails as stale from the linked folder too.
    std::fs::write(source.join("lsc-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let stale = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&stale.stdout), String::from_utf8_lossy(&stale.stderr));
    assert!(!stale.status.success() && said.contains("stale"), "a stale line from the linked folder: {said}");

    // The same with main.lsc named directly (a link into the source tree):
    // judged from the given folder, not refused as outside it.
    let named = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg("main.lsc")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&named.stdout), String::from_utf8_lossy(&named.stderr));
    assert!(!said.contains("is outside the folder of the given"), "main.lsc named directly: {said}");
    assert!(!named.status.success() && said.contains("stale"), "main.lsc named directly: {said}");

    // `--counts` through a link of another name judges against the file it
    // names: a count of 3 over the named file's 2, not over the root
    // lsc-baselines.txt's 1.
    std::fs::write(source.join("other-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    std::os::unix::fs::symlink(source.join("other-baselines.txt"), runfiles.join("other-baselines.txt"))
        .unwrap();
    std::fs::write(runfiles.join("counts.txt"), "hand-json main.lsc 3\n").unwrap();
    // `--counts` judges only a check that is on (LSC_HAND_JSON=on, as under
    // Bazel's test_env).
    let counted = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .env("LSC_HAND_JSON", "on")
        .args(["fix", "--write-baseline", "hand-json", "--check", "--counts", "--baselines"])
        .arg(runfiles.join("other-baselines.txt"))
        .arg("counts.txt")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&counted.stdout), String::from_utf8_lossy(&counted.stderr));
    assert!(!counted.status.success() && said.contains("allows 2"), "--counts through another link: {said}");
    assert!(!said.contains("allows 1"), "--counts read the folder's lsc-baselines.txt: {said}");

    // A write through the link acts on the file it names, as before: the
    // rewrite drops the stale line, and with no lines left removes the real
    // file; the link itself stays a link.
    let wrote = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&wrote.stdout), String::from_utf8_lossy(&wrote.stderr));
    assert!(wrote.status.success(), "a write through the link: {said}");
    assert!(!source.join("lsc-baselines.txt").exists(), "the real file is rewritten (removed): {said}");
    assert!(std::fs::symlink_metadata(&given).unwrap().file_type().is_symlink(), "the link stays a link");
    let _ = std::fs::remove_dir_all(&base);
}

/// A `.lsc` link to a file under the same root counts once, under the file's
/// own path, walked or named: `--initial` writes a line for the file and none
/// for the link. A
/// link to a file outside the root still counts by its own path, as the test
/// above shows.
#[test]
fn a_link_within_the_tree_is_not_counted_twice() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-in-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("real.lsc"), "fn body(x: str) -> str:\n  f'{\"name\": \"${x}\"}'\n").unwrap();
    std::os::unix::fs::symlink("../real.lsc", base.join("sub").join("link.lsc")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let wrote = Command::new(lsc_test_compiler::path())
        .current_dir(&base)
        // The link named directly, as well as walked: it still counts as the file.
        .args(["fix", "--write-baseline", "hand-json", "--initial", "--baselines", "lsc-baselines.txt"])
        .args([".", "sub/link.lsc"])
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&wrote.stdout), String::from_utf8_lossy(&wrote.stderr));
    assert!(wrote.status.success(), "--initial: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert!(lines.contains("hand-json real.lsc 1"), "the file's own line: {lines}{said}");
    assert!(!lines.contains("link.lsc"), "no line for the link: {lines}");
    let _ = std::fs::remove_dir_all(&base);
}
