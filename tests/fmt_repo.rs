//! Every committed `.lsc` file is formatted as `lsc fmt` writes it (AGENTS.md
//! example 17: one formatter, used everywhere). A file that is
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
//! tests/compiler_lsc_n6.rs does, and both skip hidden folders, `target`
//! and `vendor`. In a checkout with a `.git` that git can't list, it fails.
//!
//! On a pull's run in our CI it checks only the committed `.lsc` sources the
//! pull changes, since the others are main's, which main's runs check with
//! the same formatter (agreed with the CI's owners, Dec 4 2026). It
//! learns that from the CI's variables (`scope_for`): `LSC_CI_RUN=branch`,
//! a `LSC_CI_RUN_KIND` that is not `main`, and `LSC_CI_PULL_PATHS`, the
//! paths the pull changes against its merge base. It checks every file
//! anywhere else: on main, a train or a merge-train candidate, in a rerun
//! part, outside our CI, where the CI gave no paths (it could not read
//! them, or they did not fit), and on a pull that changes what `lsc fmt`
//! writes or how this test judges it (`formatter_input`): lsc's sources
//! (`compiler/`, `runtime/` and the other packages lsc is built from,
//! at least the paths our CI builds lsc's whole test set for), its
//! bootstrap pin and seed and any `carried.lsc`, the Rust toolchain and
//! cargo files, this test, its `UNFORMATTED` list and the support files it
//! loads, and an odd or quoted name (`odd_name`), as our CI's full-suite
//! rule has them. A listed path
//! that is gone fails a pull's run too, as it costs no `lsc` run. The test
//! says on standard error which files it checks and why.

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

/// Our CI's variables, as its job runner sets them: `LSC_CI_RUN` is
/// `branch` on a pull's head and `main` on main, a train or a merge-train
/// candidate, unset in a rerun part and outside the CI; `LSC_CI_RUN_KIND` is
/// `main` where a pull runs main's copy of a step; `LSC_CI_PULL_PATHS` is
/// every path the pull changes against its merge base, joined by commas,
/// unset where the CI could not read them or they did not fit.
const RUN: &str = "LSC_CI_RUN";
const RUN_KIND: &str = "LSC_CI_RUN_KIND";
const PULL_PATHS: &str = "LSC_CI_PULL_PATHS";

/// The files a run checks.
#[derive(Debug, PartialEq)]
enum Scope {
    /// Every committed source, and why.
    Every(String),
    /// On a pull that changes no input of `lsc fmt`: the paths it changes.
    Changed(BTreeSet<String>),
}

/// Which files a run checks, from the CI's `LSC_CI_RUN`, `LSC_CI_RUN_KIND`
/// and `LSC_CI_PULL_PATHS` (`None` when unset) and the packages lsc is
/// built from (`lsc_packages`, or why they can't be listed). Only a pull's
/// run that names its paths, none of them an input of `lsc fmt`, checks
/// fewer than every file, so an unknown context checks every file, as
/// main does (tests/secret_scan.rs's `mutants_wanted_for` reads the same
/// variables the same way).
fn scope_for(
    run: Option<&str>,
    run_kind: Option<&str>,
    paths: Option<&str>,
    lsc_packages: Result<&[String], &str>,
) -> Scope {
    if run != Some("branch") {
        return Scope::Every(match run {
            Some(run) => format!("{RUN}={run}, not a pull's run"),
            None => format!("{RUN} is unset, so this is not a pull's run in our CI"),
        });
    }
    if run_kind == Some("main") {
        return Scope::Every(format!("{RUN_KIND}=main: main's copy of a step"));
    }
    let paths: Vec<&str> = paths.unwrap_or("").split(',').filter(|path| !path.is_empty()).collect();
    if paths.is_empty() {
        return Scope::Every(format!(
            "{PULL_PATHS} is unset or empty: the CI did not say what the pull changes"
        ));
    }
    let lsc_packages = match lsc_packages {
        Ok(packages) => packages,
        Err(why) => return Scope::Every(format!("the packages lsc is built from can't be listed: {why}")),
    };
    if let Some(why) = paths.iter().find_map(|path| formatter_input(path, lsc_packages)) {
        return Scope::Every(why);
    }
    Scope::Changed(paths.into_iter().map(str::to_string).collect())
}

/// The files of `sources` (`sources()`) that `scope` checks, in order.
fn to_check(scope: &Scope, sources: &[String]) -> Vec<String> {
    match scope {
        Scope::Every(_) => sources.to_vec(),
        Scope::Changed(changed) => sources.iter().filter(|path| changed.contains(*path)).cloned().collect(),
    }
}

/// Why a pull that changes `path` checks every file: a change there can
/// change what `lsc fmt` writes or how this test judges a file. `None`
/// when it can't. lsc's sources are `compiler/`, `runtime/` and the other
/// packages lsc is built from (`lsc_packages`), which covers at least the
/// paths our CI builds lsc's whole test set for; then
/// the bootstrap pin and seed, any `carried.lsc`, an odd or quoted name
/// and the Rust build's files, as its full-suite rule has them, and this
/// test's own files.
fn formatter_input(path: &str, lsc_packages: &[String]) -> Option<String> {
    let under = |folder: &str| in_folder(path, folder);
    if odd_name(path) {
        return Some(format!("the pull changes {path}, an odd or quoted name, which our CI checks in full"));
    }
    if path == "carried.lsc" || path.ends_with("/carried.lsc") {
        return Some(format!("the pull changes {path}, part of lsc's bootstrap"));
    }
    if under("compiler") {
        return Some(format!("the pull changes {path}, lsc's source"));
    }
    if under("runtime") {
        return Some(format!("the pull changes {path}, which lsc compiles"));
    }
    if let Some(package) = lsc_packages.iter().find(|package| under(package)) {
        return Some(format!("the pull changes {path}, and lsc is built from {package}"));
    }
    const INPUTS: &[&str] = &[
        "release-hashes/bootstrap.pin",
        ".lsc-seed",
        "tools/ci/test-compiler",
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "rust-toolchain",
        "rust-toolchain.toml",
        ".cargo",
        ".config",
        "tests/fmt_repo.rs",
        "tests/fmt_repo",
        "tests/support/lsc_test_compiler.rs",
        "tests/support/lsc_build.rs",
        "tests/support/shared_build.rs",
        "tests/support/scratch_dirs.rs",
        "tests/support/pick_jobs.rs",
    ];
    INPUTS
        .iter()
        .any(|input| under(input))
        .then(|| format!("the pull changes {path}, an input of lsc fmt or of this test"))
}

/// Whether `path` is a name our CI's full-suite rule reads as odd or
/// quoted (one git quotes, with an edge space, or a control character,
/// `"` or `\`), or one with a byte its list of a pull's paths leaves out
/// (anything but ASCII letters, digits and `_-.+@/`) or an empty, `.` or
/// `..` part. Wider than the full-suite rule, which is the safe side: such
/// a pull checks every file. The CI itself never sends such a path: it
/// leaves `LSC_CI_PULL_PATHS` unset unless every path the pull changes is
/// made of exactly these bytes and parts (the CI's own `changedPathsFit`,
/// read on Dec 4 2026), and it joins them with commas, so no path it sends
/// holds one. This guards a value set by hand.
fn odd_name(path: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"_-.+@/".contains(&b);
    !path.bytes().all(plain) || path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
}

/// Whether `path`, relative to the repository, is `folder` or under it.
fn in_folder(path: &str, folder: &str) -> bool {
    path == folder || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The folders outside `compiler/` and `runtime/` that lsc is built from:
/// the packages compiler/lsc/package.lsc names in its `path:` lines, and
/// those they name in turn, sorted (our CI's list takes only the
/// first level's `lib/` ones). Today they are all under `lib/`. `read`
/// gives a folder's package.lsc, `None` when it can't be read; the error
/// names the package file that couldn't.
fn lsc_packages_with(read: impl Fn(&str) -> Option<String>) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec!["compiler/lsc".to_string()];
    let mut packages = Vec::new();
    while let Some(dir) = todo.pop() {
        if !seen.insert(dir.clone()) {
            continue;
        }
        let text = read(&dir).ok_or_else(|| format!("{dir}/package.lsc can't be read"))?;
        for dep in package_deps(&dir, &text) {
            let lsc_own = in_folder(&dep, "compiler") || in_folder(&dep, "runtime");
            if !lsc_own && !packages.contains(&dep) {
                packages.push(dep.clone());
            }
            todo.push(dep);
        }
    }
    packages.sort();
    Ok(packages)
}

/// `lsc_packages_with` this checkout's package files.
fn lsc_packages() -> Result<Vec<String>, String> {
    lsc_packages_with(|dir| std::fs::read_to_string(root().join(dir).join("package.lsc")).ok())
}

/// The folders a package.lsc in `dir` depends on, relative to the
/// repository, from its `path: "../<name>"` lines, as our CI reads them: a
/// comment line is skipped, and so is a key that only ends in `path:`, such
/// as `main_path:`.
fn package_deps(dir: &str, text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim().starts_with("//"))
        .filter_map(|line| {
            let key = line
                .match_indices("path:")
                .map(|(at, _)| at)
                .find(|&at| !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))?;
            let rest = &line[key + "path:".len()..];
            let inner = rest.trim().strip_prefix('"')?;
            let mut relative = &inner[..inner.find('"')?];
            let mut base = dir;
            while let Some(rest) = relative.strip_prefix("../") {
                relative = rest;
                base = base.rsplit_once('/').map_or("", |(parent, _)| parent);
            }
            Some(if base.is_empty() { relative.to_string() } else { format!("{base}/{relative}") })
        })
        .collect()
}

/// This run's `scope_for`, from its environment.
fn run_scope() -> Scope {
    let var = |name: &str| std::env::var(name).ok();
    let packages = lsc_packages();
    let packages = packages.as_deref().map_err(String::as_str);
    scope_for(var(RUN).as_deref(), var(RUN_KIND).as_deref(), var(PULL_PATHS).as_deref(), packages)
}

/// The packages lsc is built from, as its package files name them.
fn libs_for_tests() -> Vec<String> {
    lsc_packages().expect("compiler/lsc/package.lsc and the packages it names can be read")
}

#[test]
fn lsc_is_built_from_the_packages_its_package_names() {
    let libs = libs_for_tests();
    for lib in ["lib/gzip", "lib/json", "lib/jsonpath", "lib/pin", "lib/sha256"] {
        assert!(libs.iter().any(|have| have == lib), "{lib} is not in {libs:?}");
    }
    assert!(!libs.iter().any(|lib| lib == "lib/ui"), "lib/ui is in {libs:?}");
    assert!(!libs.iter().any(|lib| in_folder(lib, "compiler")), "a compiler/ folder is in {libs:?}");
    assert_eq!(
        package_deps(
            "compiler/lsc",
            concat!(
                "  // path: \"../../lib/x\"\n",
                "  Dep(name: \"a\", path: \"../../lib/a\")\n",
                "  main_path: \"m.lsc\"\n",
            )
        ),
        ["lib/a"]
    );
}

/// A package outside `compiler/`, `runtime/` and `lib/` that lsc is built
/// from, even through another package, sends a pull that changes it to the
/// full check; a package file that can't be read checks every file and
/// names that file.
#[test]
fn every_package_lsc_is_built_from_counts_and_an_unread_one_is_named() {
    const LSC: &str = "Dep(name: \"c\", path: \"../codegen\")\nDep(name: \"j\", path: \"../../lib/json\")\n";
    const CODEGEN: &str = "Dep(name: \"t\", path: \"../../tools/tables\")\n";
    let files = |dir: &str| -> Option<String> {
        match dir {
            "compiler/lsc" => Some(LSC.into()),
            "compiler/codegen" => Some(CODEGEN.into()),
            "lib/json" | "tools/tables" => Some(String::new()),
            _ => None,
        }
    };
    let packages = lsc_packages_with(files).unwrap();
    assert_eq!(packages, ["lib/json", "tools/tables"]);
    let scope =
        scope_for(Some("branch"), None, Some("docs/a.md,tools/tables/t.lsc"), Ok(packages.as_slice()));
    assert!(matches!(&scope, Scope::Every(why) if why.contains("tools/tables")), "{scope:?}");

    let unread = |dir: &str| if dir == "lib/json" { None } else { files(dir) };
    let why = lsc_packages_with(unread).unwrap_err();
    assert_eq!(why, "lib/json/package.lsc can't be read");
    let scope = scope_for(Some("branch"), None, Some("lib/ui/check.lsc"), Err(why.as_str()));
    assert!(matches!(&scope, Scope::Every(why) if why.contains("lib/json/package.lsc")), "{scope:?}");
}

/// A pull's run that changes no input of `lsc fmt` checks exactly the
/// committed sources it changes: not its other files, deleted paths or
/// the rest of the tree.
#[test]
fn a_pull_checks_exactly_the_lsc_files_it_changes() {
    let libs = libs_for_tests();
    let sources: Vec<String> = ["lib/ui/check.lsc", "lib/ui/node.lsc", "examples/hello/main.lsc"]
        .iter()
        .map(|path| path.to_string())
        .collect();
    let changed = "lib/ui/check.lsc,docs/reference.md,tests/dom_layers.rs,lib/ui/gone.lsc,lib/ui/package.lsc";
    for run_kind in [None, Some("pull")] {
        let scope = scope_for(Some("branch"), run_kind, Some(changed), Ok(libs.as_slice()));
        assert!(matches!(scope, Scope::Changed(_)), "{scope:?}");
        assert_eq!(to_check(&scope, &sources), ["lib/ui/check.lsc"]);
    }
    let scope = scope_for(Some("branch"), None, Some("docs/reference.md"), Ok(libs.as_slice()));
    assert_eq!(to_check(&scope, &sources), Vec::<String>::new());
}

/// A pull that changes lsc, its pin or seed, the toolchain or this test's
/// own files checks every file, whatever else it changes.
#[test]
fn a_pull_that_changes_the_formatter_checks_every_file() {
    let libs = libs_for_tests();
    let sources: Vec<String> =
        ["lib/ui/check.lsc", "examples/hello/main.lsc"].iter().map(|path| path.to_string()).collect();
    for input in [
        "compiler/lsc/fmt.lsc",
        "compiler/lsc/carried.lsc",
        "compiler/codegen/emit.lsc",
        "runtime/lsc_rt.c",
        "lib/json/json.lsc",
        "lib/pin/pin.lsc",
        "release-hashes/bootstrap.pin",
        ".lsc-seed/lsc",
        "tools/ci/test-compiler",
        "Cargo.lock",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "tests/fmt_repo.rs",
        "tests/fmt_repo/unformatted",
        "tests/support/lsc_test_compiler.rs",
        "tests/support/lsc_build.rs",
        "carried.lsc",
        "tools/x/carried.lsc",
        "\"lib/ui/a b.lsc\"",
        "lib/ui/a b.lsc",
        "lib/ui/a\\b.lsc",
        "lib/ui/caf\u{e9}.lsc",
        "lib//ui/a.lsc",
        "lib/./ui/a.lsc",
        "lib/ui/../a.lsc",
        "/lib/ui/a.lsc",
    ] {
        let paths = format!("lib/ui/check.lsc,{input}");
        let scope = scope_for(Some("branch"), Some("pull"), Some(&paths), Ok(libs.as_slice()));
        assert!(matches!(&scope, Scope::Every(why) if why.contains(input)), "{input}: {scope:?}");
        assert_eq!(to_check(&scope, &sources), sources, "{input}");
    }
    for not_input in [
        "lib/ui/node.lsc",
        "compilers.md",
        "lib/jsonx/a.lsc",
        "tests/fmt_repo_other.rs",
        "tools/x/notcarried.lsc",
        "lib/ui/a-b_c+d@e.v2.lsc",
    ] {
        assert_eq!(formatter_input(not_input, &libs), None, "{not_input}");
    }
    let scope = scope_for(Some("branch"), None, Some("lib/ui/check.lsc"), Err("x/package.lsc can't be read"));
    assert!(matches!(scope, Scope::Every(_)), "{scope:?}");
}

/// Main, main's copy of a step on a pull, a rerun part or a run outside
/// our CI, and a pull the CI gave no paths for check every file.
#[test]
fn main_and_an_unknown_run_check_every_file() {
    let libs = libs_for_tests();
    let sources: Vec<String> =
        ["lib/ui/check.lsc", "examples/hello/main.lsc"].iter().map(|path| path.to_string()).collect();
    let changed = Some("lib/ui/check.lsc");
    for (run, run_kind, paths) in [
        (Some("main"), None, changed),
        (Some("main"), Some("main"), changed),
        (None, None, changed),
        (None, None, None),
        (Some(""), None, changed),
        (Some("branch"), Some("main"), changed),
        (Some("branch"), None, None),
        (Some("branch"), Some("pull"), Some("")),
        (Some("branch"), Some("pull"), Some(",")),
    ] {
        let scope = scope_for(run, run_kind, paths, Ok(libs.as_slice()));
        assert!(matches!(scope, Scope::Every(_)), "{run:?} {run_kind:?} {paths:?}: {scope:?}");
        assert_eq!(to_check(&scope, &sources), sources);
    }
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
    let scope = run_scope();
    let sources = sources();
    let files = to_check(&scope, &sources);
    match &scope {
        Scope::Every(why) => eprintln!("fmt_repo: checks all {} committed .lsc files: {why}", files.len()),
        Scope::Changed(changed) => eprintln!(
            "fmt_repo: checks the {} committed .lsc file(s) among the {} path(s) this pull changes, which change \
             no input of lsc fmt (main checks all {})",
            files.len(),
            changed.len(),
            sources.len()
        ),
    }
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
    let present: BTreeSet<&str> = sources.iter().map(String::as_str).collect();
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
