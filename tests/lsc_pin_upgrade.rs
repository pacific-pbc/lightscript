//! `lsc pin upgrade` (docs/update.md,
//! "Project pins") against the fake forge of tests/lsc_update/forge.rs. The
//! project's validation is the fake lsc in its `validate` mode: it writes the
//! `LSC` it sees to a file, prints three lines, and passes or fails.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Output};

#[path = "lsc_update/forge.rs"]
mod forge;
use forge::*;

/// The lsc these tests run (forge.rs, `tool`): the lsc under test here
/// (tests/support/lsc_test_compiler.rs). Unused
/// where tests/compiler_lsc_update.rs includes this file, which names lsc-bound.
#[allow(dead_code)]
fn lsc_under_test() -> PathBuf {
    PathBuf::from(lsc_test_compiler::path())
}

/// A target this machine is not, which a release may list.
fn other() -> &'static str {
    if TARGET == "aarch64-apple-darwin" { "x86_64-apple-darwin" } else { "aarch64-apple-darwin" }
}

/// This machine's `[lsc_sha256]` key, as Note's pin spells it.
fn short_key() -> &'static str {
    match TARGET {
        "x86_64-unknown-linux-gnu" => "x86_64-linux",
        "aarch64-unknown-linux-gnu" => "aarch64-linux",
        "aarch64-apple-darwin" => "aarch64-macos",
        _ => "x86_64-macos",
    }
}

/// A Linux `[lsc_sha256]` key, and its target, that is neither this machine
/// nor `other()`.
fn target_of_missing() -> (&'static str, &'static str) {
    if TARGET == "aarch64-unknown-linux-gnu" {
        ("x86_64-linux", "x86_64-unknown-linux-gnu")
    } else {
        ("aarch64-linux", "aarch64-unknown-linux-gnu")
    }
}

/// A project folder with a pin, a `src/` folder to run from, and the fake
/// validation as `validate-tool`.
struct Project {
    dir: PathBuf,
    pin: PathBuf,
    text: String,
}

impl Project {
    fn new(setup: &Setup, name: &str, text: &str) -> Project {
        let dir = setup.work.join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let tool = dir.join("validate-tool");
        std::fs::write(&tool, fake_lsc()).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let pin = dir.join("lightscript.pin");
        std::fs::write(&pin, text).unwrap();
        std::fs::set_permissions(&pin, std::fs::Permissions::from_mode(0o640)).unwrap();
        Project { dir, pin, text: text.to_string() }
    }

    /// `lsc pin upgrade <args>`, from the project's `src/`.
    fn upgrade(&self, setup: &Setup, args: &[&str]) -> Output {
        finish(self.start(setup, args))
    }

    /// `lsc pin upgrade <args>`, started and left running.
    fn start(&self, setup: &Setup, args: &[&str]) -> Child {
        let mut command = setup.lsc();
        command.args(["pin", "upgrade"]).args(args).current_dir(self.dir.join("src"));
        command.spawn().unwrap()
    }

    fn read(&self) -> String {
        std::fs::read_to_string(&self.pin).unwrap()
    }

    /// The pin's bytes, inode and change times: all kept when lsc writes
    /// nothing.
    fn stamp(&self) -> (String, u64, i64, i64, u32) {
        let meta = std::fs::metadata(&self.pin).unwrap();
        (self.read(), meta.ino(), meta.mtime(), meta.mtime_nsec(), meta.mode() & 0o7777)
    }

    /// The `LSC` the validation saw, from the pin's folder.
    fn seen_lsc(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("seen-lsc")).ok()
    }
}

/// The `line <n>: - <old>` and `line <n>: + <new>` lines lsc printed.
fn changed_lines(stdout: &str) -> Vec<String> {
    stdout.lines().filter(|line| line.starts_with("  line ")).map(str::to_string).collect()
}

fn diff(number: usize, old: &str, new: &str) -> Vec<String> {
    vec![format!("  line {number}: - {old}"), format!("  line {number}: + {new}")]
}

/// Each file, folder and link under `dir`, with each file's size and each
/// link's target.
fn listing(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(dir).unwrap().display().to_string();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.push(format!("{name} -> {}", std::fs::read_link(&path).unwrap().display()));
            } else if meta.is_dir() {
                out.push(format!("{name}/"));
                folders.push(path);
            } else {
                out.push(format!("{name} {} bytes", meta.len()));
            }
        }
    }
    out.sort();
    out
}

fn releases() -> (Release, Release) {
    let mut a = Release::fake(A);
    a.others = vec![(other().to_string(), "8".repeat(64))];
    let mut b = Release::fake(B);
    b.others = vec![(other().to_string(), "9".repeat(64))];
    (a, b)
}

#[test]
fn each_pin_shape_upgrades_and_prints_the_lines_that_change() {
    let setup = Setup::new("pin-shapes");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));

    // Shape 1, a bare commit line: refused unless --no-validate, which
    // rewrites the one line and keeps the shape.
    let bare = Project::new(&setup, "bare", &format!("# an app's lsc\n{A}\n"));
    let refused = failed(&bare.upgrade(&setup, &[]));
    assert!(refused.contains("is a bare commit line, which has no room for a `validate` line"), "{refused}");
    assert!(refused.contains(&format!("  commit = \"{A}\"\n  validate = [")), "{refused}");
    assert!(setup.forge.seen().is_empty(), "a refused pin read the forge");
    assert_eq!(bare.read(), bare.text);
    let out = succeeded(&bare.upgrade(&setup, &["--no-validate"]));
    assert_eq!(changed_lines(&out), diff(2, A, B), "{out}");
    assert!(
        out.contains(&format!("commit: {A} -> {B}")) && out.contains("sha256: the pin names none"),
        "{out}"
    );
    assert!(out.contains("validation: none (--no-validate)"), "{out}");
    assert_eq!(bare.read(), format!("# an app's lsc\n{B}\n"));

    // Shape 2, `commit` and one `lsc_sha256`: the target is the one whose
    // sha256 in the old release is the pin's.
    let keys = format!(
        "# trellis-evals: the lsc this project builds with\ncommit = \"{A}\"\nlsc_sha256 = \"{}\"  # {TARGET}\n\
         validate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\nother = \"kept\"\n",
        a.sha256
    );
    let project = Project::new(&setup, "keys", &keys);
    let out = succeeded(&project.upgrade(&setup, &[]));
    let mut want = diff(2, &format!("commit = \"{A}\""), &format!("commit = \"{B}\""));
    want.extend(diff(
        3,
        &format!("lsc_sha256 = \"{}\"  # {TARGET}", a.sha256),
        &format!("lsc_sha256 = \"{}\"  # {TARGET}", b.sha256),
    ));
    assert_eq!(changed_lines(&out), want, "{out}");
    assert!(out.contains(&format!("sha256 {TARGET}: {} -> {}", a.sha256, b.sha256)), "{out}");
    assert_eq!(project.read(), keys.replace(A, B).replace(&a.sha256, &b.sha256));
    assert_eq!(project.stamp().4, 0o640, "the pin's mode changed");

    // Shape 2 again, with the old release's manifest gone from main: its
    // lines in the release hash list name the target.
    setup
        .forge
        .state
        .lock()
        .unwrap()
        .routes
        .remove(&format!("{API}/raw/release-hashes/releases/{}.json?ref={MAIN}", a.tag()));
    let listed = Project::new(&setup, "keys-listed", &keys);
    let out = succeeded(&listed.upgrade(&setup, &["--no-validate"]));
    assert_eq!(changed_lines(&out), want, "{out}");
    assert_eq!(listed.read(), project.read());

    // Shape 3, an [lsc_sha256] table: each row with a sha256 is updated
    // from the new manifest; a "commit-only" row is kept as written, once the
    // new release has its target; with --keep-tables the [vendored] table is
    // kept. (Note's real pin is shape 2: note_s_real_pin_upgrades.)
    let table = format!(
        "# a per-target lsc pin\ncommit = \"{A}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n\
         \n[lsc_sha256]\n\"{short}\" = \"commit-only\"\n{other} = \"{eights}\"  # another machine\n\n\
         [vendored]\n\"lib/ot\" = \"0123\"\nlist = [\n  \"x\",\n]\n",
        short = short_key(),
        other = other(),
        eights = "8".repeat(64),
    );
    let project = Project::new(&setup, "table", &table);
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("has [vendored], which lsc pin upgrade does not read or update"), "{refused}");
    assert!(refused.contains("Re-copy each [vendored] path from lightscript"), "{refused}");
    assert_eq!(project.read(), table);
    let out = succeeded(&project.upgrade(&setup, &["--keep-tables"]));
    assert!(out.contains("kept as they were (--keep-tables): [vendored]"), "{out}");
    let kept = format!("[lsc_sha256] row `{}`: kept \"commit-only\" as the pin wrote it", short_key());
    assert!(out.contains(&kept), "{out}");
    let mut want = diff(2, &format!("commit = \"{A}\""), &format!("commit = \"{B}\""));
    want.extend(diff(
        7,
        &format!("{} = \"{}\"  # another machine", other(), "8".repeat(64)),
        &format!("{} = \"{}\"  # another machine", other(), "9".repeat(64)),
    ));
    assert_eq!(changed_lines(&out), want, "{out}");
    let expected = table.replace(A, B).replace(&"8".repeat(64), &"9".repeat(64));
    assert_eq!(project.read(), expected);
    assert_eq!(project.stamp().4, 0o640, "the pin's mode changed");

    // No run moved `current`; each put B in versions/ once.
    assert_eq!(setup.current(), None);
    assert_eq!(setup.versions(), [B]);
    assert_eq!(setup.asset_downloads(), 1, "a kept version was downloaded again");
}

/// A pinned release from before manifests were on main: lsc pin upgrade
/// finds the shape-2 pin's target in that release's own hash file, where
/// main has one, and never asks for the whole list (which reaches lsc's
/// 16 MiB cap around Jan 2027).
#[test]
fn a_pinned_release_without_a_manifest_reads_its_own_hash_file() {
    let setup = Setup::new("pin-own-hashes");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    // A's manifest is not on main: a release from before manifests.
    let old_manifest = format!("{API}/raw/release-hashes/releases/{}.json?ref={MAIN}", a.tag());
    setup.forge.state.lock().unwrap().routes.retain(|target, _| target != &old_manifest);
    let own = format!("{API}/raw/release-hashes/lsc/{}.sha256?ref={MAIN}", a.tag());
    setup.forge.route(&own, ok(format!("{}  {}  {}\n", a.sha256, a.asset(), a.tag())));
    // B, the new release, is unsigned here: its own hash file keeps its
    // check off the whole list too.
    let b_own = format!("{API}/raw/release-hashes/lsc/{}.sha256?ref={MAIN}", b.tag());
    setup.forge.route(&b_own, ok(format!("{}  {}  {}\n", b.sha256, b.asset(), b.tag())));
    let whole = format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}");
    let text = format!(
        "commit = \"{A}\"\nlsc_sha256 = \"{}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n",
        a.sha256
    );
    let project = Project::new(&setup, "own-hashes", &text);
    let before = setup.forge.seen().len();
    let out = succeeded(&project.upgrade(&setup, &["--dry-run"]));
    assert!(out.contains("passed every check"), "{out}");
    let asked = setup.forge.seen();
    assert!(asked[before..].contains(&own), "{:?}", &asked[before..]);
    assert!(!asked[before..].iter().any(|t| t == &whole), "{:?}", &asked[before..]);
}

/// Note's lightscript.pin as it is on Note's main (copied from
/// a downstream repository at 8c6b3fb5, Oct 7 2026): `commit`, one `lsc_sha256` for a
/// locally built lsc that no release names, and a `[vendored]` table.
/// Note's own reader (tests/pinned/mod.rs) refuses any other top-level key,
/// so the pin can carry no `validate` line.
const NOTE_PIN: &str = include_str!("lsc_pin_upgrade/note.pin");
const NOTE_COMMIT: &str = "01378676540cb248828ad2d4f00a945c44702140";
const NOTE_SHA256: &str = "184e23a95b4400b6bda578bc5005a9b2c02f1074af7be855eecf331e707ea530";

#[test]
fn note_s_real_pin_upgrades() {
    let setup = Setup::new("pin-note");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let text = NOTE_PIN.replace(NOTE_COMMIT, A);
    assert_ne!(text, NOTE_PIN, "the copy of Note's pin names another commit");
    let project = Project::new(&setup, "note", &text);

    // No release has Note's locally built lsc: the dry run says to name the
    // target, and that the [vendored] table needs --keep-tables.
    let refused = failed(&project.upgrade(&setup, &["--dry-run", "--no-validate"]));
    assert!(refused.contains("cannot tell which target `lsc_sha256` is for"), "{refused}");
    assert!(refused.contains("Name it with --target <triple>"), "{refused}");
    let without_tables = failed(&project.upgrade(&setup, &["--no-validate", "--target", TARGET]));
    assert!(without_tables.contains("has [vendored]"), "{without_tables}");
    assert_eq!(project.read(), text);
    let out = succeeded(&project.upgrade(&setup, &["--dry-run", "--no-validate", "--target", short_key()]));
    assert!(out.contains("a real run refuses this pin") && out.contains("--keep-tables"), "{out}");
    assert_eq!(project.read(), text);

    // With both: commit and lsc_sha256 move, every other byte is kept, and
    // the result is still a pin that Note's reader takes (only `commit` and
    // `lsc_sha256` at the top, and the [vendored] rows).
    let args = ["--no-validate", "--target", TARGET, "--keep-tables"];
    let out = succeeded(&project.upgrade(&setup, &args));
    assert!(out.contains(&format!("sha256 {TARGET}: {NOTE_SHA256} -> {}", b.sha256)), "{out}");
    assert!(out.contains("kept as they were (--keep-tables): [vendored]"), "{out}");
    assert_eq!(project.read(), text.replace(A, B).replace(NOTE_SHA256, &b.sha256));
    let mut section = "";
    for line in project.read().lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if line.starts_with('[') {
            section = line;
            continue;
        }
        let key = line.split_once('=').unwrap().0.trim();
        assert!(matches!((section, key), ("", "commit" | "lsc_sha256") | ("[vendored]", _)), "{line}");
    }

    // Note's documented "commit-only" value, Note's way of skipping the
    // sha256 check, is kept as written: only `commit` moves, and lsc says so.
    // It needs no --target; with one, the new release must have it.
    let only = text.replace(NOTE_SHA256, "commit-only");
    let commit_only = Project::new(&setup, "note-commit-only", &only);
    let out = succeeded(&commit_only.upgrade(&setup, &["--no-validate", "--keep-tables"]));
    assert!(out.contains("lsc_sha256: kept \"commit-only\" as the pin wrote it"), "{out}");
    assert_eq!(
        changed_lines(&out),
        diff(18, &format!("commit = \"{A}\""), &format!("commit = \"{B}\"")),
        "{out}"
    );
    assert_eq!(commit_only.read(), only.replace(A, B));
    let with_target = Project::new(&setup, "note-commit-only-target", &only);
    succeeded(&with_target.upgrade(&setup, &["--no-validate", "--keep-tables", "--target", TARGET]));
    assert_eq!(with_target.read(), only.replace(A, B));
    let missing = Project::new(&setup, "note-commit-only-missing", &only);
    let refused = failed(
        &missing.upgrade(&setup, &["--no-validate", "--keep-tables", "--target", target_of_missing().1]),
    );
    assert!(refused.contains("lsc pin upgrade drops no target"), "{refused}");
    assert_eq!(missing.read(), only);

    // --target is for a single lsc_sha256 line, and names a release target.
    let table = Project::new(
        &setup,
        "table-target",
        &format!("commit = \"{A}\"\n[lsc_sha256]\n\"{TARGET}\" = \"commit-only\"\n"),
    );
    let refused = failed(&table.upgrade(&setup, &["--no-validate", "--target", TARGET]));
    assert!(refused.contains("--target names the target of a single `lsc_sha256` line"), "{refused}");
    let refused = failed(&project.upgrade(&setup, &["--no-validate", "--target", "sparc-sun-solaris"]));
    assert!(refused.contains("is not one of"), "{refused}");
}

/// A downstream repository's pin: `commit`, `version_output` (its Bazel toolchain rule
/// checks `lsc --version` against it), `verified_target` and `verified_on`.
#[test]
fn a_downstream_pins_identity_lines_follow_the_commit() {
    let setup = Setup::new("pin-identity");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let pin = |validate: &str, target: &str| {
        format!(
            "commit = \"{A}\"\nversion_output = \"lsc {A}\"\nverified_target = \"{target}\"\n\
             verified_on = \"2026-10-14\"\n{validate}"
        )
    };

    // With no validation (a pin-bump bot's run, which the project's CI then
    // gates): `commit` and `version_output` follow the release, and the
    // verified lines are kept, since nothing verified the new lsc here.
    let text = pin("", other());
    let project = Project::new(&setup, "bot", &text);
    let out = succeeded(&project.upgrade(&setup, &["--no-validate"]));
    let mut want = diff(1, &format!("commit = \"{A}\""), &format!("commit = \"{B}\""));
    want.extend(diff(2, &format!("version_output = \"lsc {A}\""), &format!("version_output = \"lsc {B}\"")));
    assert_eq!(changed_lines(&out), want, "{out}");
    assert!(out.contains("verified_target and verified_on: kept"), "{out}");
    assert_eq!(project.read(), text.replace(A, B));

    // With the pin's validation: it ran here, today, so the verified lines
    // say so.
    let validate = "validate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n";
    let text = pin(validate, other());
    let project = Project::new(&setup, "validated", &text);
    let out = succeeded(&project.upgrade(&setup, &[]));
    assert!(out.contains("validation passed: exit code 0"), "{out}");
    let now = project.read();
    assert!(now.starts_with(&format!(
        "commit = \"{B}\"\nversion_output = \"lsc {B}\"\nverified_target = \"{TARGET}\"\nverified_on = \"20"
    )), "{now}");
    assert!(!now.contains("2026-10-14") && now.ends_with(validate), "{now}");

    // A `verified_target` that the new release lacks is refused before any
    // download: lsc pin upgrade drops no target.
    let mut b_without_other = Release::fake(B);
    b_without_other.others.clear();
    setup.publish(&[&a, &b_without_other], Some(&b_without_other));
    let project = Project::new(&setup, "dropped", &pin("", other()));
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &["--no-validate"]));
    assert!(refused.contains(&format!("lists no {} build", other())), "{refused}");
    assert!(refused.contains("`verified_target` names it, and lsc pin upgrade drops no target"), "{refused}");
    assert_eq!(project.stamp(), stamp);
}

#[test]
fn a_passing_validation_sees_the_new_lsc_in_the_pin_folder() {
    let setup = Setup::new("pin-pass");
    let (a, b) = releases();
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    setup.publish(&[&a, &b], Some(&b));
    // A shell would run `exit 7`; with no shell, it is one more argument.
    let text = format!(
        "commit = \"{A}\"\nlsc_sha256 = \"{}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \
         \"pass\", \"; exit 7\"]\n",
        a.sha256
    );
    let project = Project::new(&setup, "app", &text);
    let out = succeeded(&project.upgrade(&setup, &[]));
    let lsc = setup.root.join("versions").join(B).join("lsc");
    assert_eq!(project.seen_lsc(), Some(lsc.display().to_string()), "{out}");
    assert!(out.contains("validation passed: exit code 0"), "{out}");
    assert!(out.contains("current did not move") && out.contains("does not commit it"), "{out}");
    // It writes no source: it says which `lsc migrate` to run.
    assert!(out.contains(&format!("then run `{} migrate", lsc.display())), "{out}");
    assert_eq!(project.read(), text.replace(A, B).replace(&a.sha256, &b.sha256));
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.versions(), [A, B]);
    let log = std::fs::read_to_string(setup.root.join("update.log")).unwrap();
    let last: Vec<&str> = log.lines().rev().take(2).collect();
    assert!(last[1].ends_with(&format!("pin upgrade put {B} in versions/")), "{log}");
    assert!(last[0].ends_with(&format!("pin upgrade wrote {}: {A} -> {B}", project.pin.display())), "{log}");

    // Again: the pin names the release already, and nothing runs.
    std::fs::remove_file(project.dir.join("seen-lsc")).unwrap();
    let stamp = project.stamp();
    let out = succeeded(&project.upgrade(&setup, &[]));
    assert!(out.contains("nothing to change: the pin names lsc-b2b2b2b2 already"), "{out}");
    assert_eq!(project.stamp(), stamp);
    assert_eq!(project.seen_lsc(), None, "the validation ran with nothing to change");

    // --to names a release that is not promoted: back to A.
    let out = succeeded(&project.upgrade(&setup, &["--to", "lsc-a1a1a1a1"]));
    assert!(out.contains("release: lsc-a1a1a1a1 (named by --to)"), "{out}");
    assert_eq!(project.read(), text);
    assert_eq!(
        project.seen_lsc(),
        Some(setup.root.join("versions").join(A).join("lsc").display().to_string())
    );
}

#[test]
fn a_failed_validation_keeps_the_pin_and_current() {
    let setup = Setup::new("pin-fail");
    let (a, b) = releases();
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    setup.publish(&[&a, &b], Some(&b));
    let text = format!(
        "commit = \"{A}\"\nlsc_sha256 = \"{}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \
         \"fail\"]\n",
        a.sha256
    );
    let project = Project::new(&setup, "app", &text);
    let stamp = project.stamp();
    let output = project.upgrade(&setup, &[]);
    let refused = failed(&output);
    for line in [
        "the validation's last 3 lines:",
        "| validate: building the project",
        "| validate: 12 tests ran",
        "| validate: 3 tests failed",
        "failed with exit code 1; lightscript.pin is unchanged",
        "a release with a break fails validation on code not yet migrated: run `",
    ] {
        assert!(refused.contains(line), "lacks `{line}`:\n{refused}");
    }
    // The change was printed before the validation ran against the new lsc.
    let out = String::from_utf8_lossy(&output.stdout);
    assert_eq!(changed_lines(&out).len(), 4, "{out}");
    let lsc = setup.root.join("versions").join(B).join("lsc");
    assert_eq!(project.seen_lsc(), Some(lsc.display().to_string()));
    assert_eq!(project.stamp(), stamp, "the pin changed");
    assert_eq!((setup.current().as_deref(), setup.previous()), (Some(A), None));
    assert_eq!(setup.entry_version(), format!("lsc {A}"));
    assert_eq!(setup.versions(), [A, B]);
    let log = std::fs::read_to_string(setup.root.join("update.log")).unwrap();
    assert!(log.lines().last().unwrap().ends_with("failed its validation"), "{log}");
}

#[test]
fn a_pin_with_no_validate_line_is_refused_unless_no_validate() {
    let setup = Setup::new("pin-no-validate");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let text = format!("# no validate line\ncommit = \"{A}\"\nlsc_sha256 = \"{}\"\n", a.sha256);
    let project = Project::new(&setup, "app", &text);
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("has no `validate` line"), "{refused}");
    assert!(refused.contains("such as `validate = [\"cargo\", \"test\"]`"), "{refused}");
    assert!(setup.forge.seen().is_empty(), "a refused pin read the forge");
    assert_eq!(project.stamp(), stamp);
    assert!(!setup.root.exists());

    let out = succeeded(&project.upgrade(&setup, &["--no-validate"]));
    assert!(out.contains("validation: none (--no-validate)"), "{out}");
    assert_eq!(project.read(), text.replace(A, B).replace(&a.sha256, &b.sha256));
    assert_eq!(setup.versions(), [B]);
    assert_eq!(setup.current(), None);
}

#[test]
fn a_dry_run_writes_nothing() {
    let setup = Setup::new("pin-dry-run");
    let (a, b) = releases();
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    setup.publish(&[&a, &b], Some(&b));
    let text = format!(
        "commit = \"{A}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n\n\
         [lsc_sha256]\n\"{}\" = \"{}\"\n",
        short_key(),
        a.sha256
    );
    let project = Project::new(&setup, "app", &text);
    let stamp = project.stamp();
    let root = listing(&setup.root);
    let downloads = setup.asset_downloads();
    let out = succeeded(&project.upgrade(&setup, &["--dry-run"]));
    let mut want = diff(1, &format!("commit = \"{A}\""), &format!("commit = \"{B}\""));
    want.extend(diff(
        5,
        &format!("\"{}\" = \"{}\"", short_key(), a.sha256),
        &format!("\"{}\" = \"{}\"", short_key(), b.sha256),
    ));
    assert_eq!(changed_lines(&out), want, "{out}");
    assert!(out.contains("passed every check") && out.contains("nothing was written"), "{out}");
    // An unsigned release with no hash file of its own: the whole list vouched for it.
    // "/lsc.sha256" is the whole list's name; a release's own file is "/lsc-<8 hex>.sha256".
    assert!(out.contains("passed every check: on main, ") && out.contains("/lsc.sha256, size"), "{out}");
    assert!(out.contains("validation, in a real run: `./validate-tool validate seen-lsc pass`"), "{out}");
    assert_eq!(setup.asset_downloads(), downloads + 1, "--dry-run skipped the download and its checks");
    assert_eq!(project.stamp(), stamp, "--dry-run wrote the pin");
    assert_eq!(listing(&setup.root), root, "--dry-run wrote the update root");
    assert_eq!(project.seen_lsc(), None, "--dry-run ran the validation");

    // A pin with no validate line: the dry run says a real run refuses it.
    let bare = Project::new(&setup, "bare", &format!("{A}\n"));
    let out = succeeded(&bare.upgrade(&setup, &["--dry-run"]));
    assert!(out.contains("a real run refuses this pin"), "{out}");
    assert_eq!(listing(&setup.root), root);
}

#[test]
fn a_bad_hash_or_a_missing_target_is_refused() {
    let setup = Setup::new("pin-refusals");
    let (mut a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let validate = "validate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n";
    let keys = |sha: &str| format!("commit = \"{A}\"\nlsc_sha256 = \"{sha}\"\n{validate}");
    let table =
        |key: &str| format!("commit = \"{A}\"\n{validate}[lsc_sha256]\n\"{key}\" = \"commit-only\"\n");
    let cases: Vec<(String, String, String)> = vec![
        // A sha256 that no asset of the pinned release has.
        (
            "unknown".into(),
            keys(&"f".repeat(64)),
            format!("{} is the sha256 of no lsc-a1a1a1a1 asset", "f".repeat(64)),
        ),
        // The pin's sha256 is for the other target, which B lacks.
        ("dropped".into(), keys(&"8".repeat(64)), format!("lists no {} build", other())),
        // A table row for a target the new release does not list.
        (
            "table-missing".into(),
            table(target_of_missing().0),
            format!("lists no {} build", target_of_missing().1),
        ),
        // A table row for a target the new release marks unavailable.
        (
            "table-unavailable".into(),
            table("riscv64gc-unknown-linux-gnu"),
            "has no riscv64gc-unknown-linux-gnu build: no build host".into(),
        ),
        // A malformed sha256.
        ("malformed".into(), keys("abc"), "`lsc_sha256` is not 64 lowercase hex".into()),
    ];
    let mut b_without_other = Release::fake(B);
    b_without_other.others.clear();
    setup.publish(&[&a, &b_without_other], Some(&b_without_other));
    for (name, text, says) in cases {
        let project = Project::new(&setup, &name, &text);
        let stamp = project.stamp();
        let refused = failed(&project.upgrade(&setup, &[]));
        assert!(refused.contains(&says), "{name}: wanted `{says}`:\n{refused}");
        if name != "unknown" && name != "malformed" {
            assert!(refused.contains("lsc pin upgrade drops no target"), "{name}: {refused}");
        }
        assert_eq!(project.stamp(), stamp, "{name}: the pin changed");
        assert_eq!(project.seen_lsc(), None, "{name}: the validation ran");
    }

    // One sha256 for two targets of the old release: ambiguous, refused.
    a.others = vec![(other().to_string(), a.sha256.clone())];
    setup.publish(&[&a, &b], Some(&b));
    let project = Project::new(&setup, "ambiguous", &keys(&a.sha256));
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("cannot tell which target `lsc_sha256` is for"), "{refused}");
    assert!(refused.contains(&format!("{TARGET} and {}", other())), "{refused}");
    assert_eq!(project.stamp(), stamp);

    // A bad asset hash on the forge: refused by lsc update's checks, before
    // the validation and the pin.
    let mut bad = Release::fake(B);
    let mut bytes = bad.binary.to_vec();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    bad.binary = std::sync::Arc::new(bytes);
    setup.publish(&[&Release::fake(A), &bad], Some(&bad));
    let project = Project::new(&setup, "bad-asset", &keys(&Release::fake(A).sha256));
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains(&format!("not the {} that the manifest gives", bad.sha256)), "{refused}");
    assert_eq!(project.stamp(), stamp);
    assert_eq!(project.seen_lsc(), None);
    assert!(setup.versions().is_empty());
    assert_eq!(setup.current(), None);

    // An lsc with a release key, and a release that is not signed: refused
    // by lsc update's signature check, before the validation and the pin.
    setup.publish(&[&Release::fake(A), &b], Some(&b));
    let (_, public) = release_key(&setup.work, "key-a");
    let key_list = setup.work.join("release-keys");
    std::fs::write(&key_list, format!("key-a {public}\n")).unwrap();
    let project = Project::new(&setup, "unsigned", &keys(&Release::fake(A).sha256));
    let stamp = project.stamp();
    let mut command = setup.lsc();
    command
        .args(["pin", "upgrade"])
        .current_dir(project.dir.join("src"))
        .env("LSC_UPDATE_RELEASE_KEYS", &key_list);
    let refused = failed(&finish(command.spawn().unwrap()));
    assert!(
        refused.contains(
            "release lsc-b2b2b2b2 is not signed: main has no release-hashes/releases/lsc-b2b2b2b2.json.sig, and this lsc requires a signature by one of its release keys (key-a)"
        ),
        "{refused}"
    );
    assert_eq!(project.stamp(), stamp);
    assert_eq!(project.seen_lsc(), None);
    assert!(setup.versions().is_empty());
}

/// Rules 4 and 5 (docs/update.md, "Signed manifests") with a release
/// key: `--to` may name a release whose signed sequence is lower than the
/// current one's, since a pin names the release it wants; a release signed
/// by a revoked key is refused, as `lsc update` refuses it.
#[test]
fn pin_upgrade_takes_an_older_signed_release_and_refuses_a_revoked_key() {
    let setup = Setup::new("pin-signed-order");
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let fp = fingerprint(&key_a);
    let key_list = setup.work.join("release-keys");
    std::fs::write(&key_list, format!("key-a {public_a}\n")).unwrap();
    let revoked = setup.work.join("revoked-keys");
    let a = Release::fake(A).ordered(5, &[&fp]);
    let b = Release::fake(B).ordered(3, &[&fp]);
    setup.publish(&[&a, &b], Some(&a));
    for release in [&a, &b] {
        let sig = signed(&key_a, "lsc-release", release.manifest(&setup.assets).as_bytes());
        serve_signature(&setup, release, &sig);
    }
    let installed = setup.command(&[]).env("LSC_UPDATE_RELEASE_KEYS", &key_list).spawn().unwrap();
    succeeded(&finish(installed));
    assert_eq!(setup.current().as_deref(), Some(A));
    let text =
        format!("commit = \"{A}\"\nvalidate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n");
    let project = Project::new(&setup, "app", &text);
    let upgrade = |args: &[&str], revoked_list: Option<&Path>| {
        let mut command = setup.lsc();
        command
            .args(["pin", "upgrade"])
            .args(args)
            .current_dir(project.dir.join("src"))
            .env("LSC_UPDATE_RELEASE_KEYS", &key_list);
        if let Some(list) = revoked_list {
            command.env("LSC_UPDATE_REVOKED_KEYS", list);
        }
        finish(command.spawn().unwrap())
    };

    // Sequence 3, below the current 5: the pin moves, and current does not.
    let out = succeeded(&upgrade(&["--to", "lsc-b2b2b2b2"], None));
    assert!(out.contains("validation passed"), "{out}");
    assert_eq!(project.read(), text.replace(A, B));
    assert_eq!(setup.current().as_deref(), Some(A));

    // key-a revoked: refused before the validation and the pin.
    std::fs::write(&revoked, format!("old-a {fp}\n")).unwrap();
    std::fs::remove_file(project.dir.join("seen-lsc")).unwrap();
    let stamp = project.stamp();
    let refused = failed(&upgrade(&["--to", "lsc-a1a1a1a1"], Some(&revoked)));
    assert!(
        refused.contains(&format!(
            "release lsc-a1a1a1a1 is signed by the release key key-a ({fp}), which this lsc lists as revoked (old-a), so lsc refuses it"
        )),
        "{refused}"
    );
    assert_eq!(project.stamp(), stamp);
    assert_eq!(project.seen_lsc(), None);
}

#[test]
fn help_and_usage_name_the_command() {
    let help = std::process::Command::new(lsc_test_compiler::path()).arg("--help").output().unwrap();
    assert!(
        String::from_utf8_lossy(&help.stdout)
            .contains("lsc pin upgrade [--to <commit>] [--dry-run] [--no-validate]")
    );
    let setup = Setup::new("pin-help");
    let help = succeeded(&finish(setup.lsc().args(["pin", "upgrade", "--help"]).spawn().unwrap()));
    assert!(help.contains("--no-validate") && help.contains("LSC set to the new lsc"), "{help}");
    let wrong = failed(&finish(setup.lsc().args(["pin", "upgrade", "--force"]).spawn().unwrap()));
    assert!(wrong.contains("unknown argument `--force`"), "{wrong}");
    let wrong = failed(&finish(setup.lsc().args(["pin", "upgrade", "--to", "xyz"]).spawn().unwrap()));
    assert!(wrong.contains("lsc pin upgrade: --to takes 8 to 40 lowercase hex"), "{wrong}");
    let none = failed(&finish(setup.lsc().args(["pin", "upgrade"]).spawn().unwrap()));
    assert!(none.contains("no lightscript.pin in"), "{none}");
}

#[test]
fn a_writable_root_a_kept_folder_and_a_hash_list_that_disagrees_are_refused() {
    let setup = Setup::new("pin-root-refusals");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let validate = "validate = [\"./validate-tool\", \"validate\", \"seen-lsc\", \"pass\"]\n";
    let plain = format!("commit = \"{A}\"\n{validate}");
    let list_url = format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}");
    let list = {
        let state = setup.forge.state.lock().unwrap();
        String::from_utf8(state.routes[&list_url].body.to_vec()).unwrap()
    };
    let unchanged = |project: &Project, stamp: &(String, u64, i64, i64, u32), name: &str| {
        assert_eq!(&project.stamp(), stamp, "{name}: the pin changed");
        assert_eq!(project.seen_lsc(), None, "{name}: the validation ran");
    };

    // The hash list on main disagrees with the manifest for this machine's asset, which a pin
    // with no sha256 does not name: refused before any download, as lsc update refuses it.
    let project = Project::new(&setup, "plain", &plain);
    let stamp = project.stamp();
    setup.forge.route(&list_url, ok(list.replace(&b.sha256, &"7".repeat(64))));
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("release-hashes/lsc.sha256 gives"), "{refused}");
    unchanged(&project, &stamp, "this machine's line");

    // The same for the line of a target the pin names and this machine is not.
    let other_only =
        format!("commit = \"{A}\"\n{validate}\n[lsc_sha256]\n{} = \"{}\"\n", other(), "8".repeat(64));
    let project = Project::new(&setup, "other-only", &other_only);
    let stamp = project.stamp();
    setup.forge.route(&list_url, ok(list.replace(&"9".repeat(64), &"7".repeat(64))));
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("release-hashes/lsc.sha256 gives"), "{refused}");
    unchanged(&project, &stamp, "the other target's line");
    setup.forge.route(&list_url, ok(list));
    assert_eq!(setup.asset_downloads(), 0, "a release the hash list disagrees with was downloaded");

    // A pin whose commit shares A's tag and is another commit: A's manifest does not name it.
    let cousin = format!("{}{}", &A[..8], "c".repeat(32));
    let text = format!("commit = \"{cousin}\"\nlsc_sha256 = \"{}\"\n{validate}", a.sha256);
    let project = Project::new(&setup, "cousin", &text);
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains(&format!("is the manifest of {A}, not {cousin}")), "{refused}");
    unchanged(&project, &stamp, "cousin");

    // What an interrupted command left in staging/ goes before the release is put in versions/.
    std::fs::create_dir_all(setup.root.join("staging").join("stray")).unwrap();
    for dir in [setup.root.clone(), setup.root.join("staging")] {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(setup.staging(), 1);
    let project = Project::new(&setup, "first", &plain);
    succeeded(&project.upgrade(&setup, &[]));
    assert_eq!(project.read(), plain.replace(A, B));
    assert_eq!(setup.staging(), 0, "staging/ was not cleared");
    assert_eq!(setup.versions(), [B]);

    // A root, versions/ or staging/ that group or others may write: refused, and nothing runs.
    for name in ["root", "versions", "staging"] {
        let project = Project::new(&setup, &format!("open-{name}"), &plain);
        let stamp = project.stamp();
        let dir = if name == "root" { setup.root.clone() } else { setup.root.join(name) };
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let refused = failed(&project.upgrade(&setup, &[]));
        assert!(refused.contains("group or others may write"), "{name}: {refused}");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        unchanged(&project, &stamp, name);
    }

    // A kept versions/<commit>/lsc that changed since it was put there: refused before the
    // validation, as lsc update refuses it before the switch. The first upgrade's checks ran
    // it, so it changes by a rename over it (forge.rs, `replace_file`): one byte more, 0755.
    let kept = setup.root.join("versions").join(B).join("lsc");
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut changed = std::fs::read(&kept).unwrap();
    changed.push(b'x');
    replace_file(&kept, &changed);
    let project = Project::new(&setup, "kept", &plain);
    let stamp = project.stamp();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("holds an lsc whose sha256 is"), "{refused}");
    unchanged(&project, &stamp, "kept");
    assert_eq!(setup.asset_downloads(), 1);
}

#[test]
fn a_running_update_a_symlinked_pin_and_an_edited_pin_are_refused() {
    let setup = Setup::new("pin-file-refusals");
    let (a, b) = releases();
    setup.publish(&[&a, &b], Some(&b));
    let keys = |out: &str| {
        format!(
            "commit = \"{A}\"\nlsc_sha256 = \"{}\"\nvalidate = [\"./validate-tool\", \"validate\", \"{out}\", \
             \"pass\"]\n",
            a.sha256
        )
    };

    // An lsc update holds the lock through its download: the pin upgrade stops at the lock,
    // and downloads nothing.
    let asset = format!("/owner/lightscript/releases/download/{}/{}", b.tag(), b.asset());
    setup.assets.hold(Some(&asset));
    let update = setup.command(&[]).spawn().unwrap();
    wait_until("the updater's download", || setup.assets.seen().contains(&asset));
    let project = Project::new(&setup, "locked", &keys("seen-lsc"));
    let stamp = project.stamp();
    let mut upgrade = project.start(&setup, &[]);
    wait_until("the pin upgrade to stop, or to download", || {
        upgrade.try_wait().unwrap().is_some() || setup.asset_downloads() > 1
    });
    let downloads = setup.asset_downloads();
    setup.assets.hold(None);
    let refused = failed(&finish(upgrade));
    assert!(refused.contains("another lsc update or lsc-install is running"), "{refused}");
    assert_eq!(downloads, 1, "the pin upgrade downloaded while an update held the lock");
    assert_eq!(project.stamp(), stamp);
    succeeded(&finish(update));
    assert_eq!(setup.current().as_deref(), Some(B));

    // A pin that is a symlink: refused before any forge read, and neither the link nor its
    // target changes.
    let requests = setup.forge.seen().len();
    let project = Project::new(&setup, "linked", &keys("seen-lsc"));
    let real = project.dir.join("real.pin");
    std::fs::rename(&project.pin, &real).unwrap();
    std::os::unix::fs::symlink("real.pin", &project.pin).unwrap();
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("is not a regular file (a symlink is refused)"), "{refused}");
    assert_eq!(setup.forge.seen().len(), requests, "a symlinked pin read the forge");
    assert_eq!(std::fs::read_link(&project.pin).unwrap(), Path::new("real.pin"));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), project.text);

    // The validation rewrites the pin (here with the LSC it saw): lsc leaves that edit alone.
    let project = Project::new(&setup, "edited", &keys("lightscript.pin"));
    let refused = failed(&project.upgrade(&setup, &[]));
    assert!(refused.contains("changed while lsc pin upgrade ran, so it did not write it"), "{refused}");
    let lsc = setup.root.join("versions").join(B).join("lsc");
    assert_eq!(project.read(), lsc.display().to_string(), "lsc wrote over the validation's edit");
}

#[test]
fn an_update_during_the_validation_leaves_the_validated_binary_in_place() {
    let setup = Setup::new("pin-concurrent");
    let (a, b) = releases();
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    setup.publish(&[&a, &b], Some(&b));
    let text = format!(
        "commit = \"{A}\"\nlsc_sha256 = \"{}\"\nvalidate = [\"./validate-tool\", \"hold\", \"started\", \"flag\"]\n",
        a.sha256
    );
    let project = Project::new(&setup, "app", &text);
    let mut upgrade = project.start(&setup, &[]);
    let started = project.dir.join("started");
    wait_until("the validation to start", || std::fs::read_to_string(&started).is_ok_and(|s| !s.is_empty()));

    // The lock is free: lsc update switches to B from the kept folder while the validation runs.
    let out = succeeded(&setup.run(&[]));
    assert!(out.contains(&format!("installed lsc {B}")), "{out}");
    assert_eq!(setup.asset_downloads(), 2, "the kept folder was downloaded again");
    assert!(upgrade.try_wait().unwrap().is_none(), "the pin upgrade ended before its validation");
    std::fs::write(project.dir.join("flag"), "").unwrap();
    succeeded(&finish(upgrade));
    assert_eq!(project.read(), text.replace(A, B).replace(&a.sha256, &b.sha256));
    assert_eq!(file_sha256(&setup.root.join("versions").join(B).join("lsc")), b.sha256);
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));
}

// `lsc pin path` and `lsc pin verify` (compiler/lsc/pin.lsc, on lib/pin's
// search; docs/update.md, "Finding the pinned lsc"), run as a user runs
// them: the lsc under test as a child, from a folder under a temp project,
// with only the environment each test gives it. The candidates are a fake
// compiler, a sh script that leaves `<its path>.ran` when it is started,
// so a test can tell that lsc never started one.

/// The commit the pins of these tests name.
const PIN_COMMIT: &str = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";

/// The fake compiler whose sha256 the pin's row for this machine holds.
const PINNED: &str = "#!/bin/sh\n: > \"$0.ran\"\nexit 0\n";

/// A compiler with other bytes, which prints the pinned version.
const OTHER: &str = "#!/bin/sh\n: > \"$0.ran\"\necho lsc c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3\n";

/// A temp folder holding `project/lightscript.pin` (shape 3, with this
/// machine's row the sha256 of `PINNED`), `project/src/deep` to run from
/// and an empty `home`; gives the folder and that sha256.
fn pin_path_project(name: &str) -> (PathBuf, String) {
    let dir = fresh_dir(name);
    let staged = dir.join("staged-lsc");
    std::fs::write(&staged, PINNED).unwrap();
    let sha = file_sha256(&staged);
    std::fs::create_dir_all(dir.join("project/src/deep")).unwrap();
    std::fs::create_dir_all(dir.join("home")).unwrap();
    let pin = format!(
        "commit = \"{PIN_COMMIT}\"\nfuture_key = \"kept unread\"\n\n[lsc_sha256]\n{TARGET} = \"{sha}\"\n\n[vendored]\nx = \"y\"\n"
    );
    std::fs::write(dir.join("project/lightscript.pin"), pin).unwrap();
    (dir, sha)
}

/// Puts `bytes` at `folder`/lsc, mode 0755, and gives its resolved path.
fn put_lsc(folder: &Path, bytes: &str) -> String {
    std::fs::create_dir_all(folder).unwrap();
    let lsc = folder.join("lsc");
    std::fs::write(&lsc, bytes).unwrap();
    std::fs::set_permissions(&lsc, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::canonicalize(&lsc).unwrap().display().to_string()
}

/// Whether the fake compiler at `path` was ever started.
fn started(path: &str) -> bool {
    Path::new(&format!("{path}.ran")).exists()
}

/// `lsc pin <args>` from `dir`/project/src/deep, with HOME `dir`/home, the
/// diagnostics and timings logs off, and `vars`; nothing else of this
/// process's environment.
fn pin_cli(dir: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut command = std::process::Command::new(tool());
    command
        .arg("pin")
        .args(args)
        .current_dir(dir.join("project/src/deep"))
        .env_clear()
        .env("HOME", dir.join("home"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TIMINGS_LOG", "off");
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().unwrap()
}

/// The pin's folder's install, found from a folder below it: stdout is its
/// resolved path and a line end, exit 0, and it was not started.
#[test]
fn pin_path_prints_the_checkouts_install_from_below_the_pin() {
    let (dir, _) = pin_path_project("pin-path-checkout");
    let real = put_lsc(&dir.join(format!("project/.compiler/versions/{PIN_COMMIT}")), PINNED);
    let out = pin_cli(&dir, &["path"], &[]);
    assert_eq!(succeeded(&out), format!("{real}\n"));
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!started(&real), "lsc pin path started the compiler it found");
}

/// `LSC_PIN_DIR` from the environment: an entry that is relative is refused
/// by name and one with no install is passed over, on the way to the folder
/// that holds `<commit>/lsc`.
#[test]
fn pin_path_reads_lsc_pin_dir_from_the_environment() {
    let (dir, _) = pin_path_project("pin-path-pindir");
    let real = put_lsc(&dir.join(format!("opt/compilers/{PIN_COMMIT}")), PINNED);
    let (empty, opt) = (dir.join("empty"), dir.join("opt/compilers"));
    let entries = format!("relative/dir:{}:{}", empty.display(), opt.display());
    let got = succeeded(&pin_cli(&dir, &["path"], &[("LSC_PIN_DIR", entries.as_str())]));
    assert_eq!(got, format!("{real}\n"));
}

/// lsc's own update root, named as `lsc update` names it: from HOME, and
/// from `LSC_UPDATE_ROOT`.
#[test]
fn pin_path_finds_the_update_roots_install() {
    let (dir, _) = pin_path_project("pin-path-root");
    let home = put_lsc(&dir.join(format!("home/.local/share/lsc/versions/{PIN_COMMIT}")), PINNED);
    assert_eq!(succeeded(&pin_cli(&dir, &["path"], &[])), format!("{home}\n"));
    let given = put_lsc(&dir.join(format!("root/versions/{PIN_COMMIT}")), PINNED);
    let root = dir.join("root").display().to_string();
    let got = succeeded(&pin_cli(&dir, &["path"], &[("LSC_UPDATE_ROOT", root.as_str())]));
    assert_eq!(got, format!("{given}\n"));
}

/// Bazel's runfiles compiler, from `TEST_SRCDIR`, comes before the pin's
/// folder's install.
#[test]
fn pin_path_takes_bazels_runfiles_copy_first() {
    let (dir, _) = pin_path_project("pin-path-runfiles");
    let real = put_lsc(&dir.join("runfiles/+lsc_toolchain+lsc_toolchain"), PINNED);
    put_lsc(&dir.join(format!("project/.compiler/versions/{PIN_COMMIT}")), PINNED);
    let runfiles = dir.join("runfiles").display().to_string();
    let got = succeeded(&pin_cli(&dir, &["path"], &[("TEST_SRCDIR", runfiles.as_str())]));
    assert_eq!(got, format!("{real}\n"));
}

/// `LSC_PIN_LSC`: an absolute one is the only place looked; a relative one
/// is refused, by name, with exit 1; an empty one counts as unset.
#[test]
fn pin_path_takes_lsc_pin_lsc_from_the_environment() {
    let (dir, _) = pin_path_project("pin-path-explicit");
    let checkout = put_lsc(&dir.join(format!("project/.compiler/versions/{PIN_COMMIT}")), PINNED);
    let explicit = put_lsc(&dir.join("explicit"), PINNED);
    let absolute = dir.join("explicit/lsc").display().to_string();
    let got = succeeded(&pin_cli(&dir, &["path"], &[("LSC_PIN_LSC", absolute.as_str())]));
    assert_eq!(got, format!("{explicit}\n"));
    let refused = failed(&pin_cli(&dir, &["path"], &[("LSC_PIN_LSC", "explicit/lsc")]));
    assert!(refused.contains("explicit/lsc (the explicit lsc): not an absolute path"), "{refused}");
    assert!(!refused.contains(".compiler/versions"), "a refused LSC_PIN_LSC looked further: {refused}");
    assert_eq!(succeeded(&pin_cli(&dir, &["path"], &[("LSC_PIN_LSC", "")])), format!("{checkout}\n"));
}

/// `--use-path` takes the lsc on PATH, checked as any candidate; without it
/// PATH is not looked at.
#[test]
fn pin_path_takes_the_lsc_on_path_only_with_use_path() {
    let (dir, _) = pin_path_project("pin-path-use-path");
    let real = put_lsc(&dir.join("bin"), PINNED);
    let bin = dir.join("bin").display().to_string();
    let refused = failed(&pin_cli(&dir, &["path"], &[("PATH", bin.as_str())]));
    assert!(refused.contains("no pinned lsc found; looked in "), "{refused}");
    let got = succeeded(&pin_cli(&dir, &["path", "--use-path"], &[("PATH", bin.as_str())]));
    assert_eq!(got, format!("{real}\n"));
    assert!(!started(&real), "lsc pin path started the lsc on PATH");
}

/// A candidate with other bytes is refused without being started, and the
/// refusal names each place looked; empty TEST_SRCDIR, LSC_PIN_DIR,
/// LSC_UPDATE_ROOT and HOME count as unset.
#[test]
fn pin_path_refuses_other_bytes_unstarted_and_names_each_place() {
    let (dir, sha) = pin_path_project("pin-path-other");
    let other = put_lsc(&dir.join(format!("project/.compiler/versions/{PIN_COMMIT}")), OTHER);
    let empty = [("TEST_SRCDIR", ""), ("LSC_PIN_DIR", ""), ("LSC_UPDATE_ROOT", ""), ("HOME", "")];
    let refused = failed(&pin_cli(&dir, &["path"], &empty));
    let parts = [
        "lsc pin path: no pinned lsc found; looked in Bazel's runfiles: TEST_SRCDIR is unset".to_string(),
        format!("(the pin's folder): {other} has sha256 "),
        format!("row is {sha}; it was not run"),
        "LSC_PIN_DIR: unset".to_string(),
        "the lsc update root: neither LSC_UPDATE_ROOT nor HOME is set".to_string(),
        "lightscript.pin)".to_string(),
    ];
    for part in &parts {
        assert!(refused.contains(part.as_str()), "{part} is not in {refused}");
    }
    assert!(!started(&other), "a compiler with other bytes was started");
}

/// The other refusals: an unknown argument, no pin above the working
/// folder; and `--help`.
#[test]
fn pin_path_refuses_an_unknown_argument_and_a_folder_with_no_pin() {
    let (dir, _) = pin_path_project("pin-path-args");
    let refused = failed(&pin_cli(&dir, &["path", "--bogus"], &[]));
    assert!(refused.contains("lsc pin path: unknown argument `--bogus`"), "{refused}");
    let help = succeeded(&pin_cli(&dir, &["path", "--help"], &[]));
    assert!(help.contains("lsc pin path [--use-path]") && help.contains("lsc pin verify <path>"), "{help}");
    let bare = std::env::temp_dir().join(format!("lsc-pin-path-nopin-{}", std::process::id()));
    std::fs::create_dir_all(bare.join("project/src/deep")).unwrap();
    std::fs::create_dir_all(bare.join("home")).unwrap();
    let none = failed(&pin_cli(&bare, &["path"], &[]));
    let _ = std::fs::remove_dir_all(&bare);
    assert!(none.contains("lsc pin: no lightscript.pin in "), "{none}");
}

/// `lsc pin verify <path>`: exit 0 for the pinned bytes, exit 1 naming the
/// sha256 found and the row for other bytes, never starting either; exit 1
/// with no file named.
#[test]
fn pin_verify_checks_one_file_against_the_nearest_pin() {
    let (dir, sha) = pin_path_project("pin-verify");
    let good = put_lsc(&dir.join("good"), PINNED);
    let other = put_lsc(&dir.join("other"), OTHER);
    let passed = succeeded(&pin_cli(&dir, &["verify", good.as_str()], &[]));
    assert!(passed.contains(&format!("{good}: the lsc ")), "{passed}");
    assert!(passed.contains("names for this host"), "{passed}");
    let refused = failed(&pin_cli(&dir, &["verify", other.as_str()], &[]));
    assert!(refused.contains(&format!("{other} has sha256 ")), "{refused}");
    assert!(refused.contains(&format!("row is {sha}")), "{refused}");
    assert!(!started(&good) && !started(&other), "lsc pin verify started a compiler");
    let none = failed(&pin_cli(&dir, &["verify"], &[]));
    assert!(none.contains("lsc pin verify: name one lsc file"), "{none}");
}
