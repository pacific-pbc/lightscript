//! Every package.lock in the repository is current: `lsc pkg lock --check` passes on each. A path
//! dependency's tree is recorded as zeros, so an edit inside lib/<pkg> leaves its dependents' locks
//! current; a change to the dependency set, a directory or capabilities that leaves a lock stale
//! fails here, not later in someone else's relock.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lsc(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

/// The package.lock files git tracks, as package directories. A copy with no
/// `.git` (as in a CI run folder) lists every package.lock outside
/// `target/` and hidden folders instead: in a clean checkout, the same set.
fn locked_dirs() -> Vec<String> {
    let out = Command::new("git").current_dir(root()).args(["ls-files", "--", "*package.lock"]).output();
    let files: Vec<String> = match out {
        Ok(out) if out.status.success() => {
            String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect()
        }
        _ => {
            let mut files = Vec::new();
            lock_files(&root(), Path::new(""), &mut files);
            files
        }
    };
    let dirs: Vec<String> = files
        .iter()
        .map(|f| Path::new(f).parent().map(|p| p.display().to_string()).unwrap_or_default())
        .map(|d| if d.is_empty() { ".".to_string() } else { d })
        .collect();
    assert!(dirs.iter().any(|d| d == "lib/json/tests"), "{dirs:?}");
    dirs
}

/// Each package.lock under `dir`, as a path relative to the root, skipping
/// the root's `target/` and every hidden folder.
fn lock_files(dir: &Path, rel: &Path, files: &mut Vec<String>) {
    for item in std::fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || (rel.as_os_str().is_empty() && name == "target") {
            continue;
        }
        if item.file_type().unwrap().is_dir() {
            lock_files(&item.path(), &rel.join(&name), files);
        } else if name == "package.lock" {
            files.push(rel.join(&name).display().to_string());
        }
    }
}

/// The walk that stands in for `git ls-files` finds exactly the locks git
/// lists, tracked or untracked and not ignored, so a scratch package in a
/// working copy does not fail it. Without a git checkout there is nothing
/// to compare, so it passes.
#[test]
fn the_lock_walk_finds_what_git_lists() {
    let Ok(out) = Command::new("git")
        .current_dir(root())
        .args(["ls-files", "--cached", "--others", "--exclude-standard", "--", "*package.lock"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let mut listed: Vec<String> =
        String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect();
    let mut walked = Vec::new();
    lock_files(&root(), Path::new(""), &mut walked);
    listed.sort();
    walked.sort();
    assert!(listed.len() > 1, "{listed:?}");
    assert_eq!(walked, listed);
}

#[test]
fn every_package_lock_is_current() {
    let mut stale = Vec::new();
    for dir in locked_dirs() {
        let out = lsc(&root(), &["pkg", "lock", "--check", &dir]);
        if !out.status.success() {
            stale.push(format!("{dir}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    assert!(
        stale.is_empty(),
        "stale package locks; run `lsc pkg lock <dir>` and review the diff:\n{}",
        stale.join("\n")
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for item in std::fs::read_dir(from).unwrap() {
        let item = item.unwrap();
        let target = to.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            copy_dir(&item.path(), &target);
        } else {
            std::fs::copy(item.path(), &target).unwrap();
        }
    }
}

/// lib/json/tests locks `path ..`. Its parent's tree is recorded as zeros, so a relock is current
/// at once, and `--check` passes right after it. lib/json depends on no other package (typed
/// `Bytes` use its own base64), so it is copied alone.
#[test]
fn a_tests_package_that_locks_its_parent_is_current_after_a_relock() {
    let dir = std::env::temp_dir().join(format!("lsc-package-locks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&root().join("lib/json"), &dir.join("json"));
    std::fs::remove_file(dir.join("json/tests/package.lock")).unwrap();
    let out = lsc(&dir, &["pkg", "lock", "json/tests"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = lsc(&dir, &["pkg", "lock", "--check", "json/tests"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}
