//! Every committed `.lsc` file is formatted as `lsc fmt` writes it (AGENTS.md
//! example 17: one formatter, "use it everywhere!", Nov 4). A file that is
//! not fails this test, which names it and the command that formats it:
//!
//! ```text
//! lsc fmt --write <file>...
//! ```
//!
//! It runs `lsc fmt --check <file>` on each file with the `lsc` under test
//! (tests/support/lsc_test_compiler.rs): exit 0 is formatted, exit 1 with
//! `<file>: not formatted` its first line on stderr, and only indented lines
//! after it (the first difference and the fix), is not formatted, and exit
//! 1 with anything else is a refusal. Until the Rust lsc's sources went, it
//! formatted each file in this process with `lsc::fmt::format`. Left out,
//! because `lsc fmt` can't or mustn't format them:
//!
//! 1. `package.lsc` and `deps.lsc`, a package's manifest and a folder's list
//!    of dependencies. They are data, which `lsc fmt` reads as source and
//!    can't parse.
//! 2. `tests/fmt/<name>.in.lsc`, the formatter's inputs, unformatted on
//!    purpose (tests/fmt.rs).
//! 3. A file under `tests/` that `lsc fmt` refuses, as one that does not
//!    parse or is not UTF-8: an error fixture. Anywhere else such a file
//!    fails this test.
//! 4. The files `UNFORMATTED` lists, one path a line, each under a `#` line
//!    that says which test needs its layout. A listed file that is now
//!    formatted, or gone, fails this test until its line is deleted, so the
//!    list only shrinks.
//!
//! The files are the ones `git ls-files` lists. Where git cannot list them
//! (a copy of the tree with no `.git`), the test walks the tree instead, as
//! tests/compiler_lsc2_n6.rs does, and both skip hidden folders, `target`
//! and `vendor`. In a checkout with a `.git` that git can't list, it fails.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The files left unformatted on purpose, relative to the repository.
const UNFORMATTED: &str = "tests/fmt_repo/unformatted";

/// A folder's list of dependencies (the Rust lsc's `manifest::FOLDER_DEPS`),
/// data that `lsc fmt` can't parse.
const FOLDER_DEPS: &str = "deps.lsc";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `git args...` in the repository: its stdout, or `None` when git fails or
/// is missing.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").current_dir(root()).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

/// Whether the listing skips `path`, relative to the repository: one of its
/// folders is hidden, `target` or `vendor`.
fn skipped_folder(path: &str) -> bool {
    let mut folders: Vec<&str> = path.split('/').collect();
    folders.pop();
    folders.iter().any(|folder| folder.starts_with('.') || *folder == "target" || *folder == "vendor")
}

/// Whether `path` is a source file `lsc fmt` formats: a `.lsc` file but a
/// manifest or a folder's list of dependencies, and not a formatter input.
fn is_source(path: &str) -> bool {
    let name = Path::new(path).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    path.ends_with(".lsc")
        && name != "package.lsc"
        && name != FOLDER_DEPS
        && !(path.starts_with("tests/fmt/") && path.ends_with(".in.lsc"))
}

/// Each `.lsc` file under `dir`, as a path relative to the repository.
fn walk(dir: &Path, relative: &Path, files: &mut Vec<String>) {
    for item in std::fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        let name = item.file_name().to_string_lossy().to_string();
        let path = relative.join(&name);
        if item.file_type().unwrap().is_dir() {
            if !name.starts_with('.') && name != "target" && name != "vendor" {
                walk(&item.path(), &path, files);
            }
        } else if name.ends_with(".lsc") {
            files.push(path.to_string_lossy().to_string());
        }
    }
}

/// The committed source files, relative to the repository, sorted.
fn sources() -> Vec<String> {
    let mut files: Vec<String> = match git(&["ls-files", "-z", "--", "*.lsc"]) {
        Some(listed) => listed.split('\0').filter(|path| !path.is_empty()).map(str::to_string).collect(),
        None => {
            // A checkout git can't read (`safe.directory`, no git on the PATH)
            // would check untracked files too: say so rather than walk.
            assert!(
                !root().join(".git").exists(),
                "`git ls-files` failed in a git checkout; run it in {} to see why",
                root().display()
            );
            eprintln!(
                "git cannot list the files here, so this checks the .lsc files a walk of the tree finds"
            );
            let mut files = Vec::new();
            walk(&root(), Path::new(""), &mut files);
            files
        }
    };
    files.retain(|path| is_source(path) && !skipped_folder(path));
    files.sort();
    assert!(files.len() > 2000, "only {} .lsc files", files.len());
    files
}

/// The paths `UNFORMATTED` lists. Blank lines and `#` comments are skipped.
fn unformatted() -> BTreeSet<String> {
    let text = std::fs::read_to_string(root().join(UNFORMATTED)).unwrap();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// What `lsc fmt --check` finds in one file.
#[derive(Clone, Copy, PartialEq)]
enum Found {
    Formatted,
    NotFormatted,
    Refused,
}

/// `lsc fmt --check <path>`, run in the repository. Any end but exit 0 or
/// 1, such as a signal, fails the test with what it printed: a formatter
/// that crashes on a fixture is not a refusal.
fn check(path: &str) -> Found {
    let output = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .args(["fmt", "--check", path])
        .output()
        .unwrap_or_else(|error| panic!("running {} fmt --check {path}: {error}", lsc_test_compiler::path()));
    let stderr = String::from_utf8_lossy(&output.stderr);
    match output.status.code() {
        Some(0) => Found::Formatted,
        Some(1) if not_formatted_report(path, &stderr) => Found::NotFormatted,
        Some(1) => Found::Refused,
        _ => panic!(
            "`lsc fmt --check {path}` ended with {}, not 0 or 1:\nstdout: {}\nstderr: {stderr}",
            output.status,
            String::from_utf8_lossy(&output.stdout)
        ),
    }
}

/// Whether `stderr` is `lsc fmt --check`'s report that `path` is not
/// formatted: `<path>: not formatted`, then only indented lines (an lsc built
/// before that report existed wrote none).
fn not_formatted_report(path: &str, stderr: &str) -> bool {
    let mut lines = stderr.lines();
    lines.next() == Some(format!("{path}: not formatted").as_str())
        && stderr.ends_with('\n')
        && lines.all(|line| line.starts_with(' '))
}

/// `path` as one operand of a shell command, as lsc fmt's own report
/// writes it: `./` before a path that starts with `-`, then as it is when
/// every byte is plain, else in single quotes.
fn operand_word(path: &str) -> String {
    let path = if path.starts_with('-') { format!("./{path}") } else { path.to_string() };
    let plain =
        !path.is_empty() && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-+@%,:".contains(&b));
    if plain { path } else { format!("'{}'", path.replace('\'', "'\\''")) }
}

#[test]
fn the_repair_command_quotes_each_operand() {
    assert_eq!(operand_word("tools/a-b.lsc"), "tools/a-b.lsc");
    assert_eq!(operand_word("a b.lsc"), "'a b.lsc'");
    assert_eq!(operand_word("it's.lsc"), "'it'\\''s.lsc'");
    assert_eq!(operand_word("-draft.lsc"), "./-draft.lsc");
}

/// `not_formatted_report` takes the bare line and the line with its
/// indented hint, and nothing else: no final newline, another file's line,
/// or an unindented line after it is a refusal.
#[test]
fn a_report_is_its_first_line_then_indented_lines() {
    let hint =
        "  line 1 is `x=1` where lsc fmt writes `x = 1`; to format it in place: lsc fmt --write a.lsc\n";
    assert!(not_formatted_report("a.lsc", "a.lsc: not formatted\n"));
    assert!(not_formatted_report("a.lsc", &format!("a.lsc: not formatted\n{hint}")));
    assert!(!not_formatted_report("a.lsc", "a.lsc: not formatted"));
    assert!(!not_formatted_report("a.lsc", &format!("a.lsc: not formatted\n{}", hint.trim_end())));
    assert!(!not_formatted_report("a.lsc", "b.lsc: not formatted\n"));
    assert!(!not_formatted_report("a.lsc", "a.lsc: not formatted\nb.lsc: not formatted\n"));
    assert!(!not_formatted_report("a.lsc", &format!("a.lsc: not formatted\n{hint}error: x\n")));
}

/// `check` of each file, in the order given, on a worker pool: one thread
/// per CPU, at most 16, and at most the jobs the job scheduler reserved for the
/// run, each file holding one of the run's slots while it is checked
/// (tests/support/pick_jobs.rs).
fn check_all(files: &[String]) -> Vec<Found> {
    let workers = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(pick_jobs::reserved_jobs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(vec![Found::Formatted; files.len()]);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(path) = files.get(index) else { break };
                    let result = {
                        let _slot = pick_jobs::run_slot();
                        check(path)
                    };
                    found.lock().unwrap()[index] = result;
                }
            });
        }
    });
    found.into_inner().unwrap()
}

#[test]
fn every_committed_lsc_file_is_formatted() {
    let files = sources();
    let listed = unformatted();
    let found = check_all(&files);
    let mut not_formatted = Vec::new();
    let mut refused = Vec::new();
    let mut now_formatted = Vec::new();
    for (path, found) in files.iter().zip(found) {
        match (found, listed.contains(path)) {
            (Found::NotFormatted, false) => not_formatted.push(path.as_str()),
            (Found::Refused, false) if !path.starts_with("tests/") => refused.push(path.as_str()),
            (Found::Formatted, true) => now_formatted.push(path.as_str()),
            _ => {}
        }
    }
    let present: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let gone: Vec<&str> = listed.iter().map(String::as_str).filter(|path| !present.contains(path)).collect();
    let mut problems = Vec::new();
    if !not_formatted.is_empty() {
        problems.push(format!(
            "{} committed .lsc file(s) are not formatted. Format them with this checkout's lsc and commit the result:\n\n  \
             lsc fmt --write {}\n\n(`{} fmt --write ...` with the lsc under test.) A test fixture whose test needs its layout or \
             spelling goes in {UNFORMATTED} instead, under a `#` line that says which test.",
            not_formatted.len(),
            not_formatted.iter().map(|path| operand_word(path)).collect::<Vec<_>>().join(" "),
            operand_word(lsc_test_compiler::path())
        ));
    }
    if !refused.is_empty() {
        problems.push(format!(
            "`lsc fmt` refuses these files outside tests/; `lsc fmt --check <file>` says why:\n  {}",
            refused.join("\n  ")
        ));
    }
    if !now_formatted.is_empty() {
        problems.push(format!(
            "these files in {UNFORMATTED} are formatted now. If a merge formatted one, restore main's text of it \
             (`git checkout forge/main -- <file>`): its test needs that layout or spelling. If you meant to \
             format it, delete its line:\n  {}",
            now_formatted.join("\n  ")
        ));
    }
    if !gone.is_empty() {
        problems.push(format!(
            "these files in {UNFORMATTED} are not committed .lsc sources: delete their lines\n  {}",
            gone.join("\n  ")
        ));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n\n"));
}
