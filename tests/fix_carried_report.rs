//! `LSC_FIX_CARRIED=report|off` (compiler/lsc/fix.lsc, `fxCarriedReport`;
//! the maintainers' spec). Unset or `off`, `lsc fix` asks no
//! edit of lsc's carried library modules (`Program.fix_kept_modules`,
//! typer_errors.lsc `fixWrites`), so a user's fix proposes no edit to a file
//! it cannot write. `report` treats them as written, as a library author's
//! fix sees those files, and names each carried file its rules would edit,
//! with the rules, writing none of them; with `--check` such a file makes
//! the run exit 3, "would change", or 1 where an error is left
//! (fix_sources.lsc, `fxWriteFiles`).
//!
//! No carried file on main has an edit left, so the tests run an lsc that
//! carries one (`fixture_lsc`): built from this checkout with
//! lib/push/routes.lsc given a sure encode's always-true `String` test (a
//! warning, and under `report` the error `dead-type-test` settles), and carried.lsc that file's sha256. A
//! carried file is one lsc reads from its home and holds
//! to the sha256 it was built with (compiler/lsc/sources.lsc,
//! `readCarried`), so the fixture needs its own build, made once per run and
//! shared by every test process (tests/support/shared_build.rs). An lsc
//! with no home region reads the checkout above its executable
//! (compiler/lsc/home.lsc), here a fixture tree of the process's own.
//! lsc/push is then a carried module of package `lsc` (import scope
//! "carried"), not a `--dep lsc=` copy, which `lsc fix` fixes in place.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

// lsc_test_compiler loads its own copies through lsc_build.rs; each copy
// is its own module, so clippy's `duplicate_mod` is allowed here.
#[path = "support/shared_build.rs"]
#[allow(clippy::duplicate_mod)]
mod shared_build;

#[path = "support/scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
mod scratch_dirs;

use shared_build::sha256;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::Duration;

const MAIN: &str = "import lsc/jobs\nimport lsc/push\nimport lsc/store\n\nfn main() -> int in 0..255:\n  0\n";

/// The carried file the fixture gives an edit, and what it appends to it:
/// a sure `json.encode<T>`'s always-true `String` test as an `if`'s whole
/// condition, a warning where `lsc fix` asks no edit and, where it writes
/// (`report`), the error `dead-type-test` repairs.
const FIXTURE_FILE: &str = "lib/push/routes.lsc";
const FIXTURE_TEXT: &str = "\n// tests/fix_carried_report.rs's fixture: a sure encode's always-true `String` test.\npub struct CarriedFixture:\n  x: int\n\npub fn carriedFixture() -> str:\n  text = json.encode<CarriedFixture>(CarriedFixture(x: 1))\n  let out = \"\"\n  if text is str:\n    now out = text\n  out\n";
const CARRIED: &str = "compiler/lsc/carried.lsc";
const CARRIED_SHARD: &str = "compiler/lsc/carried_shards/lib_push.lsc";
/// The checkout's baseline file (read by compiler/lsc/baselines.lsc),
/// which `fixture_tree` copies to its tree's top.
const BASELINES: &str = "lsc-baselines.txt";

/// The fixture's one carried line under `report`.
const FIXTURE_LINE: &str = "lsc fix: carried lib file lsc/push/routes.lsc: dead-type-test (1 edit)";

/// The fixture lsc's shared build (tests/support/shared_build.rs): its
/// name, the arguments that build it before `-o`, and the CPU time it may
/// take, as tests/support/lsc_build.rs's `BUILD` and `BUILD_LIMIT`.
const FIXTURE_NAME: &str = "fix-carried-lsc";
const FIXTURE_BUILD: [&str; 4] = ["build", "compiler/lsc", "--stack", "1_gib"];
const FIXTURE_LIMIT: Duration = Duration::from_secs(2400);

/// `to`, a tree that is `from` (`relative` to the checkout) for the files
/// of `edited` to be written over: the folder of each, its package, is a
/// copy, as lsc reads only a package's own files, never a link out of it;
/// each folder on the way to one is made; everything else is a link to the
/// checkout's.
fn mirror(from: &Path, to: &Path, relative: &Path, edited: &[&Path]) {
    if edited.iter().any(|e| e.parent() == Some(relative)) {
        copy_tree(from, to);
        return;
    }
    if !edited.iter().any(|e| e.starts_with(relative)) {
        std::os::unix::fs::symlink(from, to).unwrap();
        return;
    }
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let name = entry.unwrap().file_name();
        mirror(&from.join(&name), &to.join(&name), &relative.join(&name), edited);
    }
}

/// `to`, a copy of the folder `from`: its files copied, its links made
/// again as they are.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(&source).unwrap(), &target).unwrap();
        } else if kind.is_dir() {
            copy_tree(&source, &target);
        } else {
            std::fs::copy(&source, &target).unwrap();
        }
    }
}

fn sha256_hex(text: &str) -> String {
    sha256::hex(&sha256::digest(text.as_bytes()))
}

fn root() -> PathBuf {
    std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap()
}

/// `tree`, this checkout's compiler/, lib/, runtime/ and docs/ (`mirror`),
/// with FIXTURE_FILE given FIXTURE_TEXT and, where `carried`,
/// compiler/lsc/carried_shards/lib_push.lsc holding that file's new sha256
/// (carried.lsc stays in `edited` so compiler/lsc is copied, not linked), and
/// a copy of the checkout's BASELINES at its top.
///
/// A baseline check (hand-json and the rest, compiler/lsc/baselines.lsc)
/// finds its file by walking up from a checked file's folder. With no copy,
/// the walk from the tree under target/tmp reaches the checkout's own
/// BASELINES, whose rows name `compiler/lsc/...` while the tree's files are
/// `target/tmp/.../compiler/lsc/...`. Every file then has no row and is
/// allowed 0 sites, so the fixture build failed on hand-json (from
/// `LSC_HAND_JSON` on by default, Nov 28 2026). The copy is a file, not a
/// link: the walk stops at the tree's own top, and the rows are the
/// checkout's.
fn fixture_tree(tree: &Path, carried: bool) {
    let root = root();
    let mut edited = vec![Path::new(FIXTURE_FILE)];
    if carried {
        edited.push(Path::new(CARRIED));
    }
    std::fs::create_dir_all(tree).unwrap();
    for part in ["compiler", "docs", "lib", "runtime"] {
        mirror(&root.join(part), &tree.join(part), Path::new(part), &edited);
    }
    std::fs::copy(root.join(BASELINES), tree.join(BASELINES)).unwrap();
    let old = std::fs::read_to_string(root.join(FIXTURE_FILE)).unwrap();
    let new = old.clone() + FIXTURE_TEXT;
    std::fs::write(tree.join(FIXTURE_FILE), &new).unwrap();
    if carried {
        let table = std::fs::read_to_string(root.join(CARRIED_SHARD)).unwrap();
        let (old_sha, new_sha) = (sha256_hex(&old), sha256_hex(&new));
        assert_eq!(
            table.matches(&old_sha).count(),
            1,
            "{CARRIED_SHARD} holds {FIXTURE_FILE}'s sha256 {old_sha} once"
        );
        std::fs::write(tree.join(CARRIED_SHARD), table.replace(&old_sha, &new_sha)).unwrap();
    }
}

/// The fixture lsc for this test process. Its build is shared by every
/// test process of the run, and by another worktree that shares the target
/// directory, while its key holds (tests/support/shared_build.rs): the
/// first builds it under the file lock, from a `fixture_tree` in its own
/// building folder, with no home region, and renames it into place; the
/// others wait and take it. A carried file is held to the sha256 lsc was
/// built with, so each process then runs it from a home of its own, a
/// `fixture_tree` (FIXTURE_FILE's package a copy, the rest links) in a
/// scratch folder removed when the process exits, which no other process
/// touches: an lsc with no region reads the files of the nearest folder
/// above its executable that holds runtime/strings.lsc
/// (compiler/lsc/home.lsc), so the build is linked into its bin/.
fn fixture_lsc() -> &'static Path {
    static PLACED: OnceLock<PathBuf> = OnceLock::new();
    PLACED.get_or_init(|| {
        let command = |building: &Path| {
            let tree = building.join("tree");
            fixture_tree(&tree, true);
            let mut command = Command::new(lsc_test_compiler::path());
            command
                .current_dir(&tree)
                .args(FIXTURE_BUILD)
                .arg("-o")
                .arg(building.join(FIXTURE_NAME))
                .env("LSC_FRONT_DOOR", "off")
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_FIX", "off");
            command
        };
        let mut inputs = FIXTURE_BUILD.to_vec();
        inputs.extend([FIXTURE_FILE, FIXTURE_TEXT]);
        let program = shared_build::Program {
            name: FIXTURE_NAME,
            compiler: lsc_test_compiler::path(),
            sources: &["compiler", "lib", "runtime"],
            inputs: &inputs,
            limit: FIXTURE_LIMIT,
            command: &command,
        };
        let (built, _) = shared_build::build(&program);
        let homes = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fix_carried_report").join("homes");
        scratch_dirs::sweep_once(&homes);
        let home = scratch_dirs::fresh(&homes, "home");
        fixture_tree(&home, false);
        std::fs::create_dir_all(home.join("bin")).unwrap();
        let lsc = home.join("bin").join("lsc");
        shared_build::place(&built, &lsc);
        lsc
    })
}

fn workspace(name: &str) -> PathBuf {
    workspace_with(name, MAIN)
}

/// A fresh directory holding `main` as `main.lsc`.
fn workspace_with(name: &str, main: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_carried_report")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    dir
}

/// `lsc fix --check main.lsc` in `dir` with `lsc`, with `LSC_FIX_CARRIED`
/// set to `carried` or removed.
fn fix_check_with(lsc: &Path, dir: &Path, carried: Option<&str>) -> Output {
    let mut command = Command::new(lsc);
    command
        .current_dir(dir)
        .args(["fix", "--check", "main.lsc"])
        .env("LSC_FRONT_DOOR", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX_LOG", "off");
    match carried {
        Some(value) => command.env("LSC_FIX_CARRIED", value),
        None => command.env_remove("LSC_FIX_CARRIED"),
    };
    command.output().unwrap()
}

/// `fix_check_with` the fixture lsc.
fn fix_check(dir: &Path, carried: Option<&str>) -> Output {
    fix_check_with(fixture_lsc(), dir, carried)
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

/// The carried-file lines of `text`, each checked against the format
/// `fxCarriedLines` writes: `lsc fix: carried lib file lsc/<path>.lsc: `
/// then `<rule> (<n> edit[s])`, comma-separated, or `an edit no rule
/// names`. The exact text of each case is fix_carried_lines.test.lsc's.
fn carried_lines(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("lsc fix: carried lib file ")).collect();
    for line in &lines {
        let rest = &line["lsc fix: carried lib file ".len()..];
        let (file, rules) = rest.split_once(": ").unwrap_or_else(|| panic!("{line}"));
        assert!(file.starts_with("lsc/") && file.ends_with(".lsc"), "{line}");
        if rules == "an edit no rule names" {
            continue;
        }
        for part in rules.split(", ") {
            let (rule, count) = part.split_once(" (").unwrap_or_else(|| panic!("{line}"));
            assert!(!rule.is_empty() && rule.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{line}");
            let n = count
                .strip_suffix(" edit)")
                .or_else(|| count.strip_suffix(" edits)"))
                .unwrap_or_else(|| panic!("{line}"));
            let n: usize = n.parse().unwrap_or_else(|_| panic!("{line}"));
            let plural = count.ends_with(" edits)");
            assert!(n >= 1 && plural == (n != 1), "{line}");
        }
    }
    lines
}

/// Unset and `off`: `lsc fix` asks no edit of the carried modules, so the
/// fixture's `String` test stays a warning, the check is clean and names
/// no carried file.
#[test]
fn unset_or_off_names_no_carried_file_and_is_clean() {
    for carried in [None, Some("off")] {
        let dir = workspace(&format!("clean-{}", carried.unwrap_or("unset")));
        let out = fix_check(&dir, carried);
        let text = said(&out);
        assert_eq!(out.status.code(), Some(0), "{carried:?}: {text}");
        assert!(!text.contains("carried lib file"), "{carried:?}: {text}");
        assert!(!text.contains("would rewrite in memory"), "{carried:?}: {text}");
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), MAIN);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `report` over lsc/jobs, lsc/push and lsc/store: the one carried file the
/// rules would edit, the fixture's, gets its line, in the format above, and
/// `--check` exits 3; the program's own file is untouched. Every other
/// carried line, as a file an earlier check missed, would also be in that format.
#[test]
fn report_names_each_carried_file_and_its_rule() {
    let dir = workspace("report");
    let out = fix_check(&dir, Some("report"));
    let text = said(&out);
    assert!(!text.contains("would rewrite in memory"), "{text}");
    let lines = carried_lines(&text);
    assert!(lines.contains(&FIXTURE_LINE), "{text}");
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), MAIN);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A value the switch does not take is refused before any work, naming
/// what it takes.
#[test]
fn an_unknown_value_is_refused() {
    let dir = workspace("bogus");
    let out = fix_check_with(Path::new(lsc_test_compiler::path()), &dir, Some("bogus"));
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("error: LSC_FIX_CARRIED=bogus is not a mode of lsc's fix of carried libraries: write off or report, or leave it unset for off"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `report` on lsc/push alone, which carries no lsc/jobs: exactly the
/// fixture's line, and `--check` exits 3 exactly ("would change"), on the
/// carried file alone, every carried edit being one the rules make. This is
/// the end-to-end proof that the switch reaches the run. Unset, the same
/// program is clean.
#[test]
fn report_without_jobs_exits_3_on_a_carried_change() {
    let main = "import lsc/push\n\nfn main() -> int in 0..255:\n  0\n";
    let dir = workspace_with("exact-push", main);
    let out = fix_check(&dir, Some("report"));
    let text = said(&out);
    assert_eq!(carried_lines(&text), [FIXTURE_LINE], "report named not just the fixture: {text}");
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main);
    let clean = fix_check(&dir, None);
    assert_eq!(clean.status.code(), Some(0), "unset: {}", said(&clean));
    let _ = std::fs::remove_dir_all(&dir);
}
