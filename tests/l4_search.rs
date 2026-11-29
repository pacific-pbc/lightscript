//! The pure LightScript file-search package (glob, walk, rg-style search),
//! exercised through the package-aware CLI over trees built at test time.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l4-search")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied out
/// of `lib/search` and locked there against the library (docs/l1-json.md,
/// "Language gaps" item 9).
fn workspace(name: &str) -> PathBuf {
    let directory = scratch(name);
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/search");
    let manifest = include_str!("../lib/search/harness/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/search/harness/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

fn write(root: &Path, relative: &str, contents: &[u8]) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

/// The tree that lib/search/harness/main.lsc expects; its expectations name
/// each entry. `outside/` sits beside `tree/`, for the link that leaves it.
fn fixture(base: &Path) -> PathBuf {
    let tree = base.join("tree");
    // `!/build/out.txt` cannot bring back a file under an ignored directory,
    // as in git; the spaces after `trailing.txt` do not count.
    let gitignore = "*.log\n!keep.log\n/build/\ntmp/\ndocs/**/draft.md\n# a comment\n\\#hash\ntrailing.txt   \n!/build/out.txt\n";
    write(&tree, ".gitignore", gitignore.as_bytes());
    write(&tree, ".dotfile", b"needle dot\n");
    write(&tree, ".hidden/secret.txt", b"needle hidden\n");
    write(&tree, "#hash", b"needle hash\n");
    write(&tree, "a.txt", b"alpha\nneedle one\nbeta needle\nNEEDLE caps\n");
    write(&tree, "b.log", b"needle in log\n");
    write(&tree, "keep.log", b"needle kept\n");
    write(&tree, "trailing.txt", b"needle trailing\n");
    write(&tree, "build/out.txt", b"needle build\n");
    write(&tree, "src/build/x.txt", b"needle nested build\n");
    write(&tree, "src/tmp/y.txt", b"needle tmp\n");
    write(&tree, "other/tmp", b"needle tmp file\n");
    write(&tree, "src/.gitignore", b"*.rs\n!main.rs\n");
    write(&tree, "src/main.rs", b"fn main() {\n    needle();\n}\n");
    write(&tree, "src/lib.rs", b"needle lib\n");
    write(&tree, "docs/draft.md", b"needle draft\n");
    write(&tree, "docs/a/b/draft.md", b"needle deep draft\n");
    write(&tree, "docs/final.md", b"needle final\n");
    write(&tree, "bin.dat", b"needle\0binary\n");
    let mut late = vec![b'x'; 9000];
    late.extend_from_slice(b"\0\nneedle late\n");
    write(&tree, "late.txt", &late);
    write(&tree, "deep/1/2/3/leaf.txt", b"needle leaf\n");
    write(&tree, "crlf.txt", b"needle crlf\r\nend\r\n");
    write(&tree, "uni.txt", "caf\u{e9} needle\n".as_bytes());
    // Latin-1, not UTF-8: the search reads it with fs.readTextLossy.
    write(&tree, "latin1.txt", b"caf\xe9 needle\n");
    std::fs::create_dir_all(tree.join("loop")).unwrap();
    write(base, "outside/marker.txt", b"outside\n");
    std::os::unix::fs::symlink("src", tree.join("link-dir")).unwrap();
    std::os::unix::fs::symlink("a.txt", tree.join("link-file")).unwrap();
    std::os::unix::fs::symlink("..", tree.join("loop/back")).unwrap();
    std::os::unix::fs::symlink("nowhere", tree.join("broken")).unwrap();
    std::os::unix::fs::symlink("../outside", tree.join("escape")).unwrap();
    // A file link out of `.narrow/`, for a walk narrowed to `.narrow/`.
    // Hidden, so only the hidden walk lists it.
    std::fs::create_dir_all(tree.join(".narrow")).unwrap();
    std::os::unix::fs::symlink("../../outside/marker.txt", tree.join(".narrow/escape-file")).unwrap();
    tree
}

/// Every case table in lib/search/harness/main.lsc: globs, the prefilter
/// literal, the walk (gitignore with negation and anchoring, hidden names,
/// depth limits, links and their loop, narrowing, the entry cap) and the
/// search (line numbers, columns, binary files, counts, sizes).
#[test]
fn globs_walks_and_searches() {
    let directory = workspace("cases");
    let base = scratch("fixture");
    let tree = fixture(&base);
    let tree = tree.to_str().unwrap();
    let output = succeeded(invoke(&directory, &["run", ".", "--", "cases", tree]));
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 2, "{output}");
    assert_eq!(lines[0], "search cases passed: 140", "{output}");
    eprintln!("{}", lines[1]);
}

/// Gives a directory mode 0755 again when dropped, so a test that stops
/// early leaves no directory that `cargo clean` cannot delete.
struct Searchable(PathBuf);

impl Drop for Searchable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// A name the walk lists but cannot stat: `locked/` can be read but not
/// searched (mode 0644), so `fs.info` of `locked/f.txt` fails. A strict
/// walk reports that IoError and a plain walk skips the name. With lsc the
/// `?: null` that an earlier change removed did nothing; this catches its harm with
/// `LSC_TEST_COMPILER` set to an lsc2 from before the fix this test guards.
#[test]
fn a_strict_walk_reports_a_name_it_cannot_stat() {
    use std::os::unix::fs::PermissionsExt;
    let directory = workspace("stat-error");
    let tree = scratch("stat-error-tree");
    write(&tree, "locked/f.txt", b"needle\n");
    let locked = tree.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _searchable = Searchable(locked.clone());
    // Root can search any directory, so there the name stats.
    if std::fs::symlink_metadata(locked.join("f.txt")).is_ok() {
        eprintln!("skipped: this user can search a mode 0644 directory");
        return;
    }
    let root = tree.to_str().unwrap();
    let output = succeeded(invoke(&directory, &["run", ".", "--", "stat-error", root]));
    assert_eq!(output.trim_end(), "stat-error cases passed: 2");
}

/// A regular `.gitignore` larger than the program's `--memory` budget is
/// skipped, as an unreadable one is, and the walk goes on: its reader takes
/// the file in one fallibly allocated `readAt`, where growing a buffer piece
/// by piece would stop the process at the budget.
#[test]
fn a_gitignore_past_the_memory_budget_is_skipped() {
    let directory = workspace("big-ignore");
    let tree = scratch("big-ignore-tree");
    write(&tree, "guess.txt", b"made up\n");
    write(&tree, "keep.txt", b"made up\n");
    let mut rules = b"guess.txt\n".to_vec();
    let line = [b"#".as_slice(), &[b'x'; 1022], b"\n"].concat();
    while rules.len() < 24 << 20 {
        rules.extend_from_slice(&line);
    }
    write(&tree, ".gitignore", &rules);
    let root = tree.to_str().unwrap();
    let output = succeeded(invoke(&directory, &["run", "--memory", "16_mib", ".", "--", "big-ignore", root]));
    assert_eq!(output.trim_end(), "big-ignore cases passed: 1");
    std::fs::remove_dir_all(&tree).unwrap();
}

/// A followed link to a directory that holds a name that is not UTF-8: a
/// strict walk fails with an `InvalidDataError`, whether the link is inside
/// the tree or is the walk's root, rather than leave the link untraversed
/// or read it as one file, but not one that excludes the link or stops
/// above its names; a plain walk passes over the name and counts it toward
/// `max_entries`, and two directories that differ only in such names are
/// not taken for a loop. Linux only: APFS refuses such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_strict_walk_fails_at_a_name_that_is_not_utf8_behind_a_link() {
    use std::os::unix::ffi::OsStrExt;
    let directory = workspace("not-utf8");
    let base = scratch("not-utf8-tree");
    let target = base.join("outside");
    write(&target, "good.txt", b"needle\n");
    std::fs::write(target.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "").unwrap();
    let tree = base.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::os::unix::fs::symlink(&target, tree.join("link")).unwrap();
    // `loop/a` and `loop/b` alike but for their names that are not UTF-8;
    // `a/next` leads to `b`, and `b/next` to the empty `c`.
    let looped = base.join("loop");
    for (dir, odd, next) in [("a", &b"bad-a\xff"[..], "../b"), ("b", &b"bad-b\xff"[..], "../c")] {
        write(&looped.join(dir), "good.txt", b"same\n");
        std::fs::write(looped.join(dir).join(std::ffi::OsStr::from_bytes(odd)), "").unwrap();
        std::os::unix::fs::symlink(next, looped.join(dir).join("next")).unwrap();
    }
    std::fs::create_dir_all(looped.join("c")).unwrap();
    let root = tree.to_str().unwrap();
    let output = succeeded(invoke(&directory, &["run", ".", "--", "not-utf8", root]));
    assert_eq!(output.trim_end(), "not-utf8 cases passed: 7");
}

fn rg_available() -> bool {
    Command::new("rg").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// `path:line:column` for each hit of the package, sorted, and its time.
fn package_hits(directory: &Path, root: &str, pattern: &str, flags: &str) -> (Vec<String>, String) {
    let output = succeeded(invoke(directory, &["run", ".", "--", "grep", root, pattern, flags]));
    let mut lines: Vec<String> = output.lines().map(String::from).collect();
    let summary = lines.pop().unwrap();
    lines.sort();
    (lines, summary)
}

fn rg_hits(root: &str, pattern: &str, flags: &[&str]) -> Vec<String> {
    let output = Command::new("rg")
        .args(["--line-number", "--column", "--no-heading", "--with-filename"])
        .args(flags)
        .args(["-e", pattern, root])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    // Without --only-matching, rg gives each line once, with the column of
    // its first match, as the package does.
    let mut hits: Vec<String> =
        text.lines().map(|line| line.splitn(4, ':').take(3).collect::<Vec<_>>().join(":")).collect();
    hits.sort();
    hits
}

/// Compares the package with rg over this repository's docs/ for a few
/// patterns: the same files, lines and columns. Needs `rg` on PATH; run with
/// `cargo test --test l4_search -- --ignored --nocapture`.
#[test]
#[ignore]
fn same_hits_as_rg_over_docs() {
    if !rg_available() {
        eprintln!("rg is not installed; skipped");
        return;
    }
    let directory = workspace("rg");
    let docs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs");
    let docs = docs.to_str().unwrap();
    for (pattern, flags, rg_flags) in [
        ("capability", "", &[][..]),
        ("fs\\.[a-z]+\\(", "", &[][..]),
        ("^## ", "", &[][..]),
        ("lightscript", "i", &["-i"][..]),
        ("a.b", "F", &["-F"][..]),
        ("\\d{4}-\\d\\d-\\d\\d", "", &[][..]),
    ] {
        let (ours, summary) = package_hits(&directory, docs, pattern, flags);
        let theirs = rg_hits(docs, pattern, rg_flags);
        eprintln!("{pattern:?}: package {} ({summary}), rg {}", ours.len(), theirs.len());
        assert_eq!(ours, theirs, "{pattern}");
    }
}

/// rg's matching lines under `root` and its wall time, process start
/// included, with `threads` threads.
fn rg_timed(root: &str, pattern: &str, threads: &str) -> (u64, u128) {
    let started = std::time::Instant::now();
    let output = Command::new("rg")
        .args(["--count", "--no-filename", "-j", threads, "-e", pattern, root])
        .output()
        .unwrap();
    let elapsed = started.elapsed().as_millis();
    let lines = String::from_utf8_lossy(&output.stdout).lines().filter_map(|l| l.parse::<u64>().ok()).sum();
    (lines, elapsed)
}

/// Times a search over the whole repository (its .gitignore drops target/)
/// beside rg. Reported, not asserted. The package's time is measured inside
/// the program, so it leaves out compiling and starting it.
#[test]
#[ignore]
fn time_over_the_repository() {
    let directory = workspace("time");
    let root = env!("CARGO_MANIFEST_DIR");
    for pattern in ["fn main", "capabilit(y|ies)", "[A-Z][a-z]+Error\\b", "zzz[q]qq"] {
        let (ours, summary) = package_hits(&directory, root, pattern, "q");
        assert!(ours.is_empty());
        if rg_available() {
            let (lines, many) = rg_timed(root, pattern, "0");
            let (_, one) = rg_timed(root, pattern, "1");
            eprintln!("{pattern:?}: package {summary}; rg {lines} lines in {many} ms, {one} ms with -j1");
        } else {
            eprintln!("{pattern:?}: package {summary}");
        }
    }
}
