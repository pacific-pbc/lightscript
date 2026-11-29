//! `lsc release-for <commit>` (compiler/lsc2/release_for.lsc) end to end,
//! in a throwaway git repository: four commits on main, then a commit of
//! release records, as the release records folder holds them, with commit 1
//! in both streams (`lsc-` and `lsc2-`) and commit 3 with an asset that is
//! not available. It checks the argument words, the git reads, the exit
//! codes 0, 1 and 2, the stream rule, a run from a folder below the top,
//! and the skipped record's line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("release-for")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// git in `dir` as a fixed author, reading no system or global config:
/// its standard output, which it must give with exit 0.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "release-for")
        .env("GIT_AUTHOR_EMAIL", "release-for@clips.invalid")
        .env("GIT_COMMITTER_NAME", "release-for")
        .env("GIT_COMMITTER_EMAIL", "release-for@clips.invalid")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// One release record, as the release records folder holds it, with one
/// asset for the linux target of `status`.
fn record(commit: &str, tag: &str, status: &str) -> String {
    format!(
        "{{\"schema\":1,\"commit\":\"{commit}\",\"tag\":\"{tag}\",\"targets\":[{{\"target\":\"x86_64-unknown-linux-gnu\",\"status\":\"{status}\",\"sha256\":\"sha-{tag}\",\"url\":\"https://x/{tag}\"}}]}}\n"
    )
}

/// `lsc release-for <args>` in `dir`, with git's config as `git` reads it.
fn release_for(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .arg("release-for")
        .args(args)
        .output()
        .unwrap()
}

fn said(out: &Output) -> (String, String) {
    (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

#[test]
fn release_for_finds_the_newest_release_of_its_stream_on_the_first_parent_line() {
    let repo = scratch("repo");
    git(&repo, &["init", "-q", "-b", "main", "."]);
    let mut commits = Vec::new();
    for n in 1..=4 {
        git(&repo, &["commit", "-q", "--allow-empty", "-m", &format!("c{n}")]);
        commits.push(git(&repo, &["rev-parse", "HEAD"]));
    }
    let releases = repo.join("release-hashes/releases");
    std::fs::create_dir_all(&releases).unwrap();
    std::fs::create_dir_all(repo.join("compiler/lsc2")).unwrap();
    std::fs::write(releases.join("lsc-c1.json"), record(&commits[0], "lsc-c1", "available")).unwrap();
    std::fs::write(releases.join("lsc2-c1.json"), record(&commits[0], "lsc2-c1", "available")).unwrap();
    std::fs::write(releases.join("lsc-c3.json"), record(&commits[2], "lsc-c3", "missing")).unwrap();
    std::fs::write(repo.join("compiler/lsc2/keep"), "").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "records"]);
    let c1 = &commits[0];
    let c3 = &commits[2];
    let c4 = &commits[3];

    // At c4: c3's record has no available asset, so it is skipped and named,
    // and c1's lsc- release is the answer, not its lsc2- one.
    let out = release_for(&repo, &[c4, "--from", "HEAD"]);
    let (stdout, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert_eq!(stdout, format!("lsc-c1 {c1} sha-lsc-c1 https://x/lsc-c1\n"));
    assert!(stderr.contains(&format!("skipped lsc-c3 at {c3}")), "{stderr}");

    // The lsc2 stream: c1's lsc2- release, and nothing of lsc's c3.
    let out = release_for(&repo, &[c4, "--from", "HEAD", "--stream", "lsc2"]);
    let (stdout, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert_eq!(stdout, format!("lsc2-c1 {c1} sha-lsc2-c1 https://x/lsc2-c1\n"));
    assert!(!stderr.contains("lsc-c3"), "{stderr}");

    // From a folder below the top: the same answer.
    let out = release_for(&repo.join("compiler/lsc2"), &[c4, "--from", "HEAD"]);
    let (stdout, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert_eq!(stdout, format!("lsc-c1 {c1} sha-lsc-c1 https://x/lsc-c1\n"));

    // No record for the target: one line, exit 1.
    let out = release_for(&repo, &[c4, "--from", "HEAD", "--target", "riscv64-unknown-linux-gnu"]);
    let (stdout, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.contains("no lsc release with an available riscv64-unknown-linux-gnu asset"), "{stderr}");

    // No such commit: exit 2, with git's reason.
    let out = release_for(&repo, &["nosuch", "--from", "HEAD"]);
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("nosuch is no commit in this clone (git rev-parse failed"), "{stderr}");
    assert!(!stderr.contains("): )"), "the reason is not empty: {stderr}");

    // Words it can't read: exit 2, with the usage.
    for args in [
        vec![],
        vec![c4.as_str(), "--target", "-x"],
        vec![c4.as_str(), "--stream", "rust"],
        vec![c4.as_str(), c1.as_str()],
        vec!["--from"],
    ] {
        let out = release_for(&repo, &args);
        let (_, stderr) = said(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(stderr.contains("usage: lsc release-for"), "{args:?}: {stderr}");
    }

    // --help: the usage on standard output, exit 0.
    let out = release_for(&repo, &["--help"]);
    let (stdout, _) = said(&out);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout.starts_with("usage: lsc release-for"), "{stdout}");
    let _ = std::fs::remove_dir_all(&repo);
}
