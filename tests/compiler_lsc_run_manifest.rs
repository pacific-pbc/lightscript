//! Fast start: a hit of `lsc run`
//! whose manifest finds each file and folder of the load as it was runs the
//! kept program without loading, parsing or hashing its sources
//! (compiler/lsc/run_manifest.lsc). `LSC_RUN_CACHE_LOG=2` says what the
//! manifest did. Each change that can change the build is a miss, never a
//! stale hit. Each step changes only what it names: every file starts an
//! hour old, and a step gives that age only to the file it writes and the
//! folders that hold it, so a miss shows that the manifest saw that file.
//!
//! 1. A one-file program: an edit of the same size, the file put back as a
//!    link to other text, a read-overrides list beside it, another lsc,
//!    other flags, and another working directory. An edit within 2 s of
//!    the load keeps no manifest (the racy rule), nor does a file moved
//!    into its place while its folder's time is that new; a read-overrides
//!    list that is a link to nothing, which then leads where it cannot be
//!    read, is a miss.
//! 2. A program that imports: an edit to a module, a new file in a module's
//!    folder, a new deps.lsc, an edit to a `--dep` dependency, and a link
//!    in it that led nowhere and now leads to a file outside it.
//! 3. A dependency that deps.lsc finds through a link, which then leads
//!    elsewhere, and a module that a link in a dependency names, which then
//!    leads to another folder; a
//!    `--dep` folder whose real path changes.
//! 4. A program of packages keeps no manifest.
//! 5. The one edit the states cannot see, one that keeps the size and puts
//!    the modification time back to the ns, runs the kept program; with
//!    `LSC_RUN_CACHE=verify`, the run fails and says so.
//! 6. A manifest cut short, or one that checks no file, is none.
//! 7. A run with `--grant` is another manifest, and another
//!    entry, never one of a run without grants or with others.
//! 8. The build caches' modes are read before any hit: a value that is not
//!    a mode is refused, and `off` or `verify` runs without the run cache.
//! 9. Every path the load probes in the work folder is one the manifest
//!    lists, under strace.
//!
//! On x86_64 Linux only, as tests/compiler_lsc_run.rs.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc.rs"]
mod shared_lsc;

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use shared_lsc::cpu_limit;

/// The CPU time one run may take, its builds included: well over
/// `cpu_limit::LOADED_SMT_FACTOR` times `QUIET_LARGEST`
/// (`the_limit_leaves_room_on_a_loaded_smt_host`). It still stops a run
/// that spins without end.
const LIMIT: Duration = Duration::from_secs(120);

/// The CPU time that the costliest run here took alone, with its cache
/// home empty as the test gives it: a miss of `lsc run main.lsc`, with
/// or without `--grant`, 1.9 s. On a CI host (Intel Xeon Platinum 8375C, 32 cores, 64 threads) in a
/// 16-CPU scope at host loads of 0.3 to 1.3, Nov 12 2026, main da872373,
/// one test at a time with 2 CPU workers, as a CI test thread's share
/// gives (tests/support/pick_jobs.rs).
const QUIET_LARGEST: Duration = Duration::from_secs(2);

/// This test process's own copy of the shared lsc, as in
/// tests/compiler_lsc_run.rs: the run cache and the manifest's name key
/// lsc by its identity, which another test's touch of the shared file
/// would change. The unbound one (tests/support/lsc_build.rs,
/// `lsc_unbound`): an lsc bound to a home is keyed by its code digest,
/// so a copy of it is the same compiler, and the tests here need a copy
/// that is another.
fn own_lsc() -> &'static Path {
    static OWN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let copy = shared_lsc::homed_scratch("compiler-lsc-run-manifest-own").join("lsc-copy");
        std::fs::copy(shared_lsc::lsc_unbound(), &copy).unwrap();
        copy
    })
}

/// One test's folders: `work`, the working directory its programs are
/// in, and `cache`, the cache home.
struct Case {
    work: PathBuf,
    cache: PathBuf,
}

impl Case {
    fn new(name: &str) -> Case {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("compiler-lsc2-run-manifest")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        Case { work, cache: dir.join("cache") }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.work.join(relative)
    }

    /// `text` written to `relative`, which then last changed an hour ago,
    /// as did each folder that holds it, so the racy rule trusts it
    /// (run_manifest.lsc, `manifestRacyNs`).
    fn write(&self, relative: &str, text: &str) {
        self.write_now(relative, text);
        aged(&self.path(relative));
        self.age_folders(relative);
    }

    /// Each folder from the one that holds `relative` up to `work`, last
    /// changed an hour ago: a name made in a folder changes the folder's
    /// time, which the store checks after the load (run_manifest.lsc,
    /// `manifestStore`).
    fn age_folders(&self, relative: &str) {
        let mut at = self.path(relative);
        while let Some(parent) = at.parent() {
            if !parent.starts_with(&self.work) {
                break;
            }
            aged(parent);
            at = parent.to_path_buf();
        }
    }

    /// `text` written to `relative`, with the time of the write.
    fn write_now(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A link at `relative` to `target`, in place of what was there; the
    /// folders that hold it last changed an hour ago.
    fn link(&self, relative: &str, target: &str) {
        let path = self.path(relative);
        let _ = std::fs::remove_file(&path);
        std::os::unix::fs::symlink(target, path).unwrap();
        self.age_folders(relative);
    }

    /// `compiler run <words>` in `dir`, with `extra` set.
    fn run_in(&self, compiler: &Path, dir: &Path, words: &[&str], extra: &[(&str, &str)]) -> Output {
        let mut command = Command::new(compiler);
        command.arg("run").args(words);
        self.run_command(command, dir, extra, words)
    }

    /// `command`, a run's, in `dir` with the run cache's settings and
    /// `extra`, under `LIMIT`.
    fn run_command(
        &self,
        mut command: Command,
        dir: &Path,
        extra: &[(&str, &str)],
        words: &[&str],
    ) -> Output {
        command
            .current_dir(dir)
            .stdin(Stdio::null())
            .env("XDG_CACHE_HOME", &self.cache)
            .env("LSC_RUN_CACHE_LOG", "2")
            .env("LSC_NODE_GAPS", "off")
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_RUN_CACHE_MAX_BYTES")
            .env_remove("LSC_RUN_SCRIPT");
        // The verify switches come from `extra` alone: a runner's own
        // setting (as `LSC_START_SIGNATURES=off`, its kill switch) would
        // otherwise change what a run here keys.
        for name in IMPLICIT_VERIFY {
            command.env_remove(name);
        }
        command.env_remove("LSC_START_TASKS");
        command.env_remove("LSC_START_SIGNATURES");
        // Not in CI unless `extra` says so: every marker lsc reads
        // (fix_on_build.lsc, `fixInCiOf`) is cleared and `CI` set false,
        // so a test host's own CI, as CI's `CI=1`, can't make a run
        // here verify, including `Case::expect`'s, which passes no
        // `NOT_CI`.
        for name in ["JENKINS_URL", "TF_BUILD", "TEAMCITY_VERSION"] {
            command.env_remove(name);
        }
        command.env(NOT_CI.0, NOT_CI.1);
        for (name, value) in extra {
            command.env(name, value);
        }
        cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("run {}: {error}", words.join(" ")))
    }

    /// A run of `words` in `work` that prints `out`, exits 0, and whose
    /// log says `how`: `manifest hit`, a hit of the slow way (`cache hit`,
    /// with no manifest hit), or `cache miss`.
    fn expect(&self, words: &[&str], out: &str, how: &str) -> String {
        self.expect_with(own_lsc(), &self.work, words, out, how)
    }

    fn expect_with(&self, compiler: &Path, dir: &Path, words: &[&str], out: &str, how: &str) -> String {
        let output = self.run_in(compiler, dir, words, &[]);
        let said = text(&output.stderr);
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), out),
            "run {}:\n{said}",
            words.join(" ")
        );
        let manifest_hit = said.contains("lsc run: manifest hit\n");
        match how {
            "manifest hit" => assert!(manifest_hit && said.contains("lsc run: cache hit\n"), "{said}"),
            "cache hit" => assert!(!manifest_hit && said.contains("lsc run: cache hit\n"), "{said}"),
            "cache miss" => assert!(!manifest_hit && said.contains("lsc run: cache miss\n"), "{said}"),
            _ => panic!("{how}"),
        }
        said
    }

    /// Every file and folder under `work` last changed an hour ago.
    fn age(&self) {
        age_under(&self.work);
    }
}

/// A fast-start hit cannot hide a new direct import of a flat transitive
/// dependency, or a same-name sibling created after the successful run.
#[test]
fn a_warm_run_rechecks_flat_transitive_dependency_clashes() {
    for change in ["import", "directory"] {
        let case = Case::new(&format!("flat-transitive-clash-{change}"));
        let indirect = "import p2land\n\nfn main() -> int in 0..255:\n  if p2land.answer() == 7:\n    0\n  else:\n    1\n";
        let direct = "import p2land\nimport testrunner\n\nfn main() -> int in 0..255:\n  if p2land.answer() == testrunner.answer():\n    0\n  else:\n    1\n";
        case.write("fixture_app/deps.lsc", "[]\n");
        case.write("fixture_app/main.lsc", if change == "import" { indirect } else { direct });
        case.write(
            "external/p2land/lib.lsc",
            "import testrunner\n\npub fn answer() -> int: testrunner.answer()\n",
        );
        case.write("external/testrunner/lib.lsc", "pub fn answer() -> int: 7\n");
        if change == "import" {
            case.write("fixture_app/testrunner/local.lsc", "pub fn local() -> int: 99\n");
        }
        case.age();
        let words = [
            "fixture_app/main.lsc",
            "--dep",
            "p2land=external/p2land",
            "--dep",
            "testrunner=external/testrunner",
        ];
        case.expect(&words, "", "cache miss");
        case.expect(&words, "", "manifest hit");
        if change == "import" {
            case.write("fixture_app/main.lsc", direct);
        } else {
            case.write("fixture_app/testrunner/local.lsc", "pub fn local() -> int: 99\n");
        }
        let output = case.run_in(own_lsc(), &case.work, &words, &[]);
        let said = text(&output.stderr);
        assert!(!output.status.success(), "{change}: expected a dependency clash");
        assert!(
            said.contains("the directory `testrunner/` and the dependency `testrunner` share a name: rename the directory or the dependency"),
            "{change}: {said}"
        );
        assert!(!said.contains("lsc run: manifest hit\n"), "{change}: {said}");
        assert!(!said.contains("lsc run: cache hit\n"), "{change}: {said}");
    }
}

/// A warm `lsc run` manifest hit must miss and refuse if a previously empty
/// sibling directory named like a flat dependency later gains a `.lsc` file.
#[test]
fn a_warm_run_rechecks_when_an_empty_sibling_folder_gains_an_lsc_file() {
    let case = Case::new("flat-empty-sibling-gains-lsc");
    case.write("fixture_app/deps.lsc", "[]\n");
    case.write(
        "fixture_app/main.lsc",
        "import testrunner\n\nfn main() -> int in 0..255:\n  if testrunner.answer() == 7:\n    0\n  else:\n    1\n",
    );
    case.write("external/testrunner/lib.lsc", "pub fn answer() -> int: 7\n");
    std::fs::create_dir_all(case.work.join("fixture_app/testrunner")).unwrap();
    case.age();
    let words = ["fixture_app/main.lsc", "--dep", "testrunner=external/testrunner"];
    case.expect(&words, "", "cache miss");
    case.expect(&words, "", "manifest hit");
    case.write("fixture_app/testrunner/local.lsc", "pub fn local() -> int: 99\n");
    let output = case.run_in(own_lsc(), &case.work, &words, &[]);
    let said = text(&output.stderr);
    assert!(!output.status.success(), "expected dependency clash after .lsc added");
    assert!(
        said.contains(
            "the directory `testrunner/` and the dependency `testrunner` share a name: rename the directory or the dependency"
        ),
        "{said}"
    );
    assert!(!said.contains("lsc run: manifest hit\n"), "{said}");
    assert!(!said.contains("lsc run: cache hit\n"), "{said}");
}

/// An hour ago.
fn hour_ago() -> SystemTime {
    SystemTime::now() - Duration::from_secs(3600)
}

/// `path`, a file or folder, last changed an hour ago.
fn aged(path: &Path) {
    std::fs::File::open(path).unwrap().set_modified(hour_ago()).unwrap();
}

fn age_under(path: &Path) {
    let meta = std::fs::symlink_metadata(path).unwrap();
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        for entry in std::fs::read_dir(path).unwrap() {
            age_under(&entry.unwrap().path());
        }
    }
    aged(path);
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The modification time of `path`, as `set_modified` takes it.
fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

fn printing(what: &str) -> String {
    format!("fn main[log]():\n  log(\"{what}\")\n")
}

/// A run that is no hit of any kind: its log says neither.
fn no_hit(said: &str) {
    assert!(!said.contains("manifest hit") && !said.contains("lsc run: cache hit"), "{said}");
}

/// The file loader searches above its own folder for package scope.
/// Creating a manifest there, or removing a nearer legacy-list barrier,
/// must reach the loader rather than run an old manifest hit.
#[test]
fn ancestor_package_scope_changes_invalidate_a_lone_files_manifest() {
    let case = Case::new("ancestor-package-scope");
    case.write("middle/app/main.lsc", &printing("one"));
    case.age();
    let words = ["middle/app/main.lsc"];
    let kept = case.expect(&words, "one\n", "cache miss");
    assert!(kept.contains("lsc run: manifest kept\n"), "{kept}");
    case.expect(&words, "one\n", "manifest hit");

    case.write("package.lsc", "not a package manifest\n");
    let refused = case.run_in(own_lsc(), &case.work, &words, &[]);
    assert!(!refused.status.success(), "an ancestor manifest was ignored");
    no_hit(&text(&refused.stderr));
    assert!(text(&refused.stderr).contains("package.lsc"), "{}", text(&refused.stderr));

    std::fs::remove_file(case.path("package.lsc")).unwrap();
    case.age_folders("package.lsc");
    case.expect(&words, "one\n", "manifest hit");

    // A nearer deps.lsc stops the search, even above the named file's
    // own folder. The outer invalid manifest is then irrelevant.
    case.write("middle/deps.lsc", "");
    case.write("package.lsc", "not a package manifest\n");
    let barrier = case.expect(&words, "one\n", "cache hit");
    assert!(barrier.contains("lsc run: manifest kept\n"), "{barrier}");
    case.expect(&words, "one\n", "manifest hit");
    std::fs::remove_file(case.path("middle/deps.lsc")).unwrap();
    case.age_folders("middle/deps.lsc");
    let refused = case.run_in(own_lsc(), &case.work, &words, &[]);
    assert!(!refused.status.success(), "removing the barrier left a stale hit");
    no_hit(&text(&refused.stderr));

    // A directory of the same name is not the regular file the scope
    // search tests for: existence alone is insufficient provenance.
    case.write("middle/deps.lsc", "");
    case.expect(&words, "one\n", "cache hit");
    case.expect(&words, "one\n", "manifest hit");
    std::fs::remove_file(case.path("middle/deps.lsc")).unwrap();
    std::fs::create_dir(case.path("middle/deps.lsc")).unwrap();
    case.age_folders("middle/deps.lsc");
    let refused = case.run_in(own_lsc(), &case.work, &words, &[]);
    assert!(!refused.status.success(), "a directory was mistaken for a barrier");
    no_hit(&text(&refused.stderr));
}

#[test]
fn a_one_file_programs_manifest_hits_until_its_file_or_flags_change() {
    let case = Case::new("one-file");
    case.write("main.lsc", &printing("one"));
    case.age();
    let kept = case.expect(&["main.lsc"], "one\n", "cache miss");
    assert!(kept.contains("lsc run: manifest kept\n"), "{kept}");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    // An edit of the same size. Within 2 s of the load, no manifest is
    // kept: the next run loads its sources again, and keeps one once the
    // edit is older. (Its time is set ahead, so a slow start can't age it.)
    case.write_now("main.lsc", &printing("two"));
    let ahead = SystemTime::now() + Duration::from_secs(30);
    std::fs::File::open(case.path("main.lsc")).unwrap().set_modified(ahead).unwrap();
    let racy = case.expect(&["main.lsc"], "two\n", "cache miss");
    assert!(racy.contains("no manifest kept: a file changed within 2 s of the load"), "{racy}");
    case.expect(&["main.lsc"], "two\n", "cache hit");
    aged(&case.path("main.lsc"));
    case.expect(&["main.lsc"], "two\n", "cache hit");
    case.expect(&["main.lsc"], "two\n", "manifest hit");
    // The file put back as a link to other text.
    case.write("other.lsc", &printing("six"));
    case.link("main.lsc", "other.lsc");
    case.expect(&["main.lsc"], "six\n", "cache miss");
    case.expect(&["main.lsc"], "six\n", "manifest hit");
    // A read-overrides list beside it, which lsc refuses before it builds:
    // a hit never skips that. Without it, the manifest holds again.
    case.write(
        "catalog-read-overrides.toml",
        "[[override]]\nop = \"unused\"\neffects = \"read\"\nreview = \"reviewed\"\n",
    );
    let refused = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[]);
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(!said.contains("manifest hit") && said.contains("has no read override"), "{said}");
    std::fs::remove_file(case.path("catalog-read-overrides.toml")).unwrap();
    case.expect(&["main.lsc"], "six\n", "manifest hit");
    aged(&case.work);
    // Other flags are another manifest, and another entry.
    case.expect(&["--memory", "64_mib", "main.lsc"], "six\n", "cache miss");
    case.expect(&["--memory", "64_mib", "main.lsc"], "six\n", "manifest hit");
    case.expect(&["--dev", "main.lsc"], "six\n", "cache miss");
    case.expect(&["--dev", "main.lsc"], "six\n", "manifest hit");
    case.expect(&["--stamp", "v=1", "main.lsc"], "six\n", "cache miss");
    case.expect(&["--stamp", "v=2", "main.lsc"], "six\n", "cache miss");
    case.expect(&["--stamp", "v=1", "main.lsc"], "six\n", "manifest hit");
    case.expect(&["main.lsc"], "six\n", "manifest hit");
    // Another lsc: a copy is another file, so another compiler. It sits
    // in this checkout's home, as `lsc()` does, so it reads the same files.
    let other = shared_lsc::homed_scratch("compiler-lsc-run-manifest-copy").join("lsc-copy");
    std::fs::copy(own_lsc(), &other).unwrap();
    case.expect_with(&other, &case.work, &["main.lsc"], "six\n", "cache miss");
    case.expect_with(&other, &case.work, &["main.lsc"], "six\n", "manifest hit");
    // The same words in another working directory, where `main.lsc` is
    // another file.
    case.write("elsewhere/main.lsc", &printing("ten"));
    let elsewhere = case.path("elsewhere");
    case.expect_with(own_lsc(), &elsewhere, &["main.lsc"], "ten\n", "cache miss");
    case.expect_with(own_lsc(), &elsewhere, &["main.lsc"], "ten\n", "manifest hit");
    case.expect(&["main.lsc"], "six\n", "manifest hit");
}

/// `--grant`: the grants
/// are compiled into `main`, so the manifest's name holds them, as the
/// run's key does. A granted run that took the manifest of a run without
/// grants would run that run's entry, whose `main` holds `fs.read` whole.
#[test]
fn a_granted_run_never_takes_the_manifest_of_other_grants() {
    let case = Case::new("grants");
    case.write(
        "main.lsc",
        "fn main[fs.read, log]():
  r <= fs.readTextStrict(\"main.lsc\")
  if r is IoError:
    if r is SandboxError:
      log(\"refused\")
      return
    log(\"failed: \" + r.message)
    return
  log(\"read\")
",
    );
    case.write("in/a.txt", "a");
    case.age();
    case.expect(&["main.lsc"], "read\n", "cache miss");
    case.expect(&["main.lsc"], "read\n", "manifest hit");
    let under = ["--grant", "fs.read.under=./in", "--grant", "log", "main.lsc"];
    case.expect(&under, "refused\n", "cache miss");
    case.expect(&under, "refused\n", "manifest hit");
    // A whole grant is another build again, as the key says.
    let whole = ["--grant", "fs.read", "--grant", "log", "main.lsc"];
    case.expect(&whole, "read\n", "cache miss");
    case.expect(&whole, "read\n", "manifest hit");
    case.expect(&["main.lsc"], "read\n", "manifest hit");
    case.expect(&under, "refused\n", "manifest hit");
}

/// A lowering switch builds other code, so a run under it is another
/// manifest, never the one of a run without it (run.lsc,
/// `runSwitchWords`, the words `runKey` and the manifest's name hold). Before, the manifest's
/// name held none of them, so `LSC_REUSE_VALUES=off` took the default run's
/// manifest and ran its default-lowered program (the key audit of
/// Nov 27 2026).
#[test]
fn a_lowering_switch_never_takes_the_manifest_of_a_run_without_it() {
    let case = Case::new("lowering-switch");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    case.expect(&["main.lsc"], "hi\n", "cache miss");
    case.expect(&["main.lsc"], "hi\n", "manifest hit");
    for switch in [("LSC_REUSE_VALUES", "off"), ("LSC_ZERO_AREAS", "on"), ("LSC_RUNTIME_FIRST", "on")] {
        let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[switch]);
        let said = text(&output.stderr);
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), "hi\n"),
            "{switch:?}: {said}"
        );
        assert!(
            said.contains("lsc run: cache miss\n") && !said.contains("lsc run: manifest hit\n"),
            "{switch:?} took the default run's manifest:\n{said}"
        );
    }
    case.expect(&["main.lsc"], "hi\n", "manifest hit");
}

/// A run takes the executable `lsc build` kept for the same sources (run.lsc, `builtEntry`), but not one built without a lowering switch the
/// run is under: `runBuildFlags` keys the build with the switches as
/// `lsc build` reads them (the key audit of Nov 27 2026).
#[test]
fn a_run_under_a_lowering_switch_never_takes_a_default_builds_executable() {
    let case = Case::new("built-entry-switch");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    let mut build = Command::new(own_lsc());
    build.args(["build", "main.lsc", "-o", "out"]);
    let built = case.run_command(build, &case.work, &[], &["build"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    for switch in [("LSC_REUSE_VALUES", "off"), ("LSC_RUNTIME_FIRST", "on")] {
        let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[switch]);
        let said = text(&output.stderr);
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), "hi\n"),
            "{switch:?}: {said}"
        );
        assert!(
            said.contains("lsc run: cache miss\n") && !said.contains("lsc run: cache hit\n"),
            "{switch:?} took the default build's executable:\n{said}"
        );
    }
    // Without the switch, the run takes it, as before.
    case.expect(&["main.lsc"], "hi\n", "cache hit");
}

/// Not in CI's sense, whatever the test process's environment says: CI
/// makes `LSC_CHECK_OWNERS` and `LSC_REACHED_TASKS` verify when unset
/// (check_cache.lsc, `checkOwnersMode`; reach.lsc, `reachedTasksMode`),
/// which would make the default runs here verify runs.
const NOT_CI: (&str, &str) = ("CI", "false");

/// The switches CI makes verify when unset that the CI test below unsets
/// one at a time (`NOT_CI`); others, such as `LSC_JOB_DATA`, are verify in
/// every CI run here alike, so they key those runs the same.
const IMPLICIT_VERIFY: [&str; 2] = ["LSC_CHECK_OWNERS", "LSC_REACHED_TASKS"];

/// A run of `words` in `case.work` with `extra` (and `NOT_CI`) set, that
/// prints `out` and exits 0, and its log.
fn run_with(case: &Case, words: &[&str], extra: &[(&str, &str)], out: &str) -> String {
    let mut env = vec![NOT_CI];
    env.extend_from_slice(extra);
    let output = case.run_in(own_lsc(), &case.work, words, &env);
    let said = text(&output.stderr);
    assert_eq!(
        (output.status.code(), text(&output.stdout).as_str()),
        (Some(0), out),
        "{extra:?} run {}: {said}",
        words.join(" ")
    );
    said
}

fn missed(said: &str) -> bool {
    said.contains("lsc run: cache miss\n") && !said.contains("lsc run: manifest hit\n")
}

fn manifest_hit(said: &str) -> bool {
    said.contains("lsc run: manifest hit\n")
}

/// The cut words are in the manifest's name as in `runKey` (run.lsc,
/// `runSwitchWords`): a `--dev` run, which cuts, with the reached services
/// or the walk off is another manifest than a default one's.
#[test]
fn a_cut_switch_never_takes_the_manifest_of_a_run_without_it() {
    let case = Case::new("cut-switch");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    // A `--dev` run cuts to what it reaches (run.lsc, `reachedOnlyWanted`).
    let dev = ["--dev", "main.lsc"];
    assert!(missed(&run_with(&case, &dev, &[], "hi\n")));
    assert!(manifest_hit(&run_with(&case, &dev, &[], "hi\n")));
    for switch in [("LSC_REACHED_SERVICES", "off"), ("LSC_REACHED_WALK", "off")] {
        let said = run_with(&case, &dev, &[switch], "hi\n");
        assert!(missed(&said), "{switch:?} took the default run's manifest:\n{said}");
    }
}

/// `lsc build` takes the executable a run kept under the same lowering
/// switch (run.lsc, `ranEntry`, which keys the build with
/// `runBuildFlags`), and not one a default run kept.
#[test]
fn a_build_under_a_lowering_switch_takes_only_a_run_under_it() {
    let case = Case::new("ran-entry-switch");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    let build = |extra: &[(&str, &str)]| {
        let mut command = Command::new(own_lsc());
        command.args(["build", "main.lsc", "-o", "out"]);
        let mut env = vec![NOT_CI, ("LSC_BUILD_CACHE_LOG", "1")];
        env.extend_from_slice(extra);
        let built = case.run_command(command, &case.work, &env, &["build"]);
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(0), "{said}");
        said
    };
    run_with(&case, &["main.lsc"], &[], "hi\n");
    let said = build(&[("LSC_REUSE_VALUES", "off")]);
    assert!(
        said.contains("lsc build: cache miss"),
        "a switched build took a default run's executable:\n{said}"
    );
    run_with(&case, &["main.lsc"], &[("LSC_ZERO_AREAS", "on")], "hi\n");
    let said = build(&[("LSC_ZERO_AREAS", "on")]);
    assert!(
        said.contains("lsc build: cache hit"),
        "a build under the switch did not take the run's entry:\n{said}"
    );
}

/// A verify mode compares two of the compiler's ways on the same inputs, so
/// an entry made without it was never verified: a run under it takes only
/// an entry made under the same modes (lsc_switches.lsc, `verifyKeyWords`;
/// the key audit, gap 5). An entry made under it is taken by the
/// next such run. `LSC_LINK_CODECS=verify` keeps no entry at all
/// (build_cache.lsc, `runCacheModesOff`).
#[test]
fn a_verify_run_takes_only_an_entry_made_under_the_same_verify_modes() {
    let case = Case::new("verify-modes");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    assert!(missed(&run_with(&case, &["main.lsc"], &[], "hi\n")));
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &[], "hi\n")));
    for name in ["LSC_CHECK_OWNERS", "LSC_START_TASKS", "LSC_START_SIGNATURES"] {
        let said = run_with(&case, &["main.lsc"], &[(name, "verify")], "hi\n");
        assert!(missed(&said), "{name}=verify took an entry made without it:\n{said}");
        let said = run_with(&case, &["main.lsc"], &[(name, "verify")], "hi\n");
        assert!(manifest_hit(&said), "{name}=verify did not take its own entry:\n{said}");
    }
    let said = run_with(&case, &["main.lsc"], &[("LSC_LINK_CODECS", "verify")], "hi\n");
    assert!(said.contains("lsc run: cache off: LSC_LINK_CODECS=verify\n"), "{said}");
    // The default run still takes its own.
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &[], "hi\n")));
}

/// In CI each of `IMPLICIT_VERIFY` unset is verify (`NOT_CI`), so a CI run
/// with one unset takes no entry a run with both on made, and takes
/// its own after. The other of `IMPLICIT_VERIFY` is held at `on`, as CI
/// would make it verify too and the run would miss either way.
#[test]
fn a_ci_run_with_a_verify_switch_unset_takes_only_an_entry_made_under_its_verify() {
    let case = Case::new("ci-implicit-verify");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    let mut on: Vec<(&str, &str)> = vec![("CI", "1")];
    for name in IMPLICIT_VERIFY {
        on.push((name, "on"));
    }
    assert!(missed(&run_with(&case, &["main.lsc"], &on, "hi\n")));
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &on, "hi\n")));
    for unset in IMPLICIT_VERIFY {
        let implicit: Vec<(&str, &str)> = on.iter().copied().filter(|(name, _)| *name != unset).collect();
        let said = run_with(&case, &["main.lsc"], &implicit, "hi\n");
        assert!(missed(&said), "CI's implicit {unset}=verify took an entry made under on:\n{said}");
        let said = run_with(&case, &["main.lsc"], &implicit, "hi\n");
        assert!(manifest_hit(&said), "CI's implicit {unset}=verify did not take its own entry:\n{said}");
    }
    // `LSC_START_SIGNATURES` unset is `on` in CI too (start_tasks.lsc,
    // `startSignaturesModeOf`): a CI run with it set `on` takes the entry
    // the runs above, with it unset, made.
    let mut signatures_on = on.clone();
    signatures_on.push(("LSC_START_SIGNATURES", "on"));
    let said = run_with(&case, &["main.lsc"], &signatures_on, "hi\n");
    assert!(manifest_hit(&said), "CI's unset LSC_START_SIGNATURES was not on:\n{said}");
}

/// `LSC_BORROW_CHAINED` other than `on` lowers chained element roots
/// otherwise (copied, or copied and checked; lsc_switches.lsc,
/// `withLoweringSwitchesFromEnv`), so a run under it takes only an entry made
/// under the same mode (run.lsc, `runSwitchWords`).
#[test]
fn a_chained_borrow_mode_takes_only_its_own_entry() {
    let case = Case::new("chained-modes");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    assert!(missed(&run_with(&case, &["main.lsc"], &[], "hi\n")));
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &[], "hi\n")));
    for mode in ["off", "check"] {
        let env = [("LSC_BORROW_CHAINED", mode)];
        let said = run_with(&case, &["main.lsc"], &env, "hi\n");
        assert!(missed(&said), "LSC_BORROW_CHAINED={mode} took an entry made without it:\n{said}");
        let said = run_with(&case, &["main.lsc"], &env, "hi\n");
        assert!(manifest_hit(&said), "LSC_BORROW_CHAINED={mode} did not take its own entry:\n{said}");
    }
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &[], "hi\n")));
}

/// A run under `LSC_BORROW_CHAINED=off` never takes the executable a
/// default `lsc build` made (run.lsc, `runBuildFlags`, which `builtEntry`
/// and `ranEntry` key on): without the switch in its build flags, the run
/// ran code that borrows chained elements.
#[test]
fn a_run_under_the_chained_switch_takes_no_default_build() {
    let case = Case::new("chained-build");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    let mut build = Command::new(own_lsc());
    build.args(["build", "main.lsc", "-o", "out"]);
    let built = case.run_command(build, &case.work, &[NOT_CI], &["build"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[NOT_CI, ("LSC_BORROW_CHAINED", "off")]);
    let said = text(&output.stderr);
    assert_eq!((output.status.code(), text(&output.stdout).as_str()), (Some(0), "hi\n"), "{said}");
    assert!(
        said.contains("lsc run: cache miss\n") && !said.contains("lsc run: cache hit\n"),
        "LSC_BORROW_CHAINED=off took the default build's executable:\n{said}"
    );
}

/// Under `LSC_HAND_JSON=on` the manifest names the baseline files the
/// gate's walk looks at as file lines (run_manifest.lsc,
/// `manifestBaselineFiles`): an edited baseline no longer matches, so the
/// run loads and gates again, and a baseline that no longer covers the
/// program's hand-built JSON stops it (the key audit, gap 2).
#[test]
fn an_edited_baseline_is_not_answered_by_an_old_manifest() {
    let case = Case::new("baseline-edit");
    case.write(
        "main.lsc",
        "fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n\nfn main[log]():\n  log(frame(\"1\"))\n",
    );
    case.write("lsc-baselines.txt", "hand-json main.lsc 1\n");
    case.age();
    let on = [("LSC_HAND_JSON", "on")];
    assert!(missed(&run_with(&case, &["main.lsc"], &on, "{\"name\":1}\n")));
    assert!(manifest_hit(&run_with(&case, &["main.lsc"], &on, "{\"name\":1}\n")));
    case.write_now("lsc-baselines.txt", "hand-json main.lsc 0\n");
    let mut env = vec![NOT_CI];
    env.extend_from_slice(&on);
    let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &env);
    let said = text(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "an old manifest answered an edited baseline:\n{said}");
    assert!(said.contains("hand-json"), "{said}");
}

/// The hand-built JSON function the baseline tests share: one site, at 2:3.
const HAND_FRAME: &str = "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n";

/// A run under `LSC_HAND_JSON=on` of `words` that fails with a hand-json
/// error: the gate ran, so no old manifest answered it.
fn gate_stops(case: &Case, words: &[&str]) {
    let output = case.run_in(own_lsc(), &case.work, words, &[NOT_CI, ("LSC_HAND_JSON", "on")]);
    let said = text(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "an old manifest answered an edited baseline:\n{said}");
    assert!(said.contains("hand-json"), "{said}");
}

/// A run under `LSC_HAND_JSON=on` of `words` whose edited baseline now
/// leaves `file`, a file the program imports, over its line: the run
/// passes, since an imported file off its line is a warning
/// (hand_json.lsc, `handJsonErrors`), and says that warning, which only the
/// gate writes, with no manifest hit: the gate ran, so no old manifest
/// answered it. The point of the tests below is that the manifest sees the
/// edited baseline of a module's file; the module stays imported, as a
/// nested or a dependency's baseline is a module's, so the run re-judging
/// is what shows it.
fn gate_warns(case: &Case, words: &[&str], file: &str) {
    let output = case.run_in(own_lsc(), &case.work, words, &[NOT_CI, ("LSC_HAND_JSON", "on")]);
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!manifest_hit(&said), "an old manifest answered an edited baseline:\n{said}");
    assert!(
        said.lines().any(|l| l.contains(": warning: hand-json: ") && l.contains(file)),
        "the run did not judge the edited baseline again:\n{said}"
    );
}

/// A folder program whose own folder holds the baseline: the walk starts
/// at the folder, not its parent.
#[test]
fn an_edited_baseline_of_a_folder_program_is_not_answered_by_an_old_manifest() {
    let case = Case::new("baseline-folder");
    case.write("proj/main.lsc", "import util\n\nfn main[log]():\n  log(util.frame(\"1\"))\n");
    case.write("proj/util/a.lsc", HAND_FRAME);
    case.write("proj/lsc-baselines.txt", "hand-json util/a.lsc 1\n");
    case.age();
    let on = [("LSC_HAND_JSON", "on")];
    assert!(missed(&run_with(&case, &["proj"], &on, "{\"name\":1}\n")));
    assert!(manifest_hit(&run_with(&case, &["proj"], &on, "{\"name\":1}\n")));
    case.write_now("proj/lsc-baselines.txt", "hand-json util/a.lsc 0\n");
    gate_warns(&case, &["proj"], "util/a.lsc");
}

/// A module under a baseline of its own, nearer than the program's: the
/// gate reads that one for it, and so does the manifest.
#[test]
fn an_edited_nested_baseline_of_a_module_is_not_answered_by_an_old_manifest() {
    let case = Case::new("baseline-nested");
    case.write("app/main.lsc", "import util\n\nfn main[log]():\n  log(util.frame(\"1\"))\n");
    case.write("app/util/a.lsc", HAND_FRAME);
    case.write("app/util/lsc-baselines.txt", "hand-json a.lsc 1\n");
    case.age();
    let on = [("LSC_HAND_JSON", "on")];
    let words = ["app/main.lsc"];
    assert!(missed(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    assert!(manifest_hit(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    case.write_now("app/util/lsc-baselines.txt", "hand-json a.lsc 0\n");
    gate_warns(&case, &words, "a.lsc");
}

/// A nearer baseline added between a file and the baseline that covered
/// it: the gate now reads the nearer one, which has no line for the file,
/// so the manifest must see the file that was absent. `.git` stops the walk at `w`, as in a checkout.
#[test]
fn a_nearer_baseline_added_is_not_answered_by_an_old_manifest() {
    let case = Case::new("baseline-nearer");
    case.write("w/.git/HEAD", "ref: refs/heads/main\n");
    case.write(
        "w/mid/main.lsc",
        "fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n\nfn main[log]():\n  log(frame(\"1\"))\n",
    );
    case.write("w/lsc-baselines.txt", "hand-json mid/main.lsc 1\n");
    case.age();
    let on = [("LSC_HAND_JSON", "on")];
    let words = ["w/mid/main.lsc"];
    assert!(missed(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    assert!(manifest_hit(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    case.write_now("w/mid/lsc-baselines.txt", "");
    gate_stops(&case, &words);
}

/// A `.git` made between a `--dep` package's file and the baseline that
/// covered it: the gate's root is now that folder, with no baseline there,
/// so the gate judges the file over its line (a warning, as the app imports
/// it). Only the walk's `exists` lines
/// (run_manifest.lsc, `manifestBaselineFiles`) see it: the program's own
/// `.git` probes (`gitLines`) are above `w/app`, and no `dir` block lists
/// `w/libs`.
#[test]
fn a_git_made_between_a_dependency_and_its_baseline_is_not_answered_by_an_old_manifest() {
    let case = Case::new("baseline-dep-git");
    case.write("w/.git/HEAD", "ref: refs/heads/main\n");
    case.write("w/lsc-baselines.txt", "hand-json libs/h/h.lsc 1\n");
    case.write("w/libs/h/h.lsc", HAND_FRAME);
    case.write("w/app/main.lsc", "import h\n\nfn main[log]():\n  log(h.frame(\"1\"))\n");
    case.age();
    let on = [("LSC_HAND_JSON", "on")];
    let words = ["--dep", "h=w/libs/h", "w/app/main.lsc"];
    assert!(missed(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    assert!(manifest_hit(&run_with(&case, &words, &on, "{\"name\":1}\n")));
    case.write_now("w/libs/.git/HEAD", "ref: refs/heads/main\n");
    gate_warns(&case, &words, "h.lsc");
}

/// The verify words are in the build key too (build_cache.lsc,
/// `laterInputs`): a run under a verify mode does not take a default
/// `lsc build`'s executable, and a build under it is a miss of a default
/// build's entry.
#[test]
fn a_verify_mode_never_takes_a_default_builds_executable() {
    let case = Case::new("verify-build");
    case.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    case.age();
    let build = |extra: &[(&str, &str)]| {
        let mut command = Command::new(own_lsc());
        command.args(["build", "main.lsc", "-o", "out"]);
        let mut env = vec![NOT_CI, ("LSC_BUILD_CACHE_LOG", "1")];
        env.extend_from_slice(extra);
        let built = case.run_command(command, &case.work, &env, &["build"]);
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(0), "{said}");
        said
    };
    let verify = [("LSC_CHECK_OWNERS", "verify")];
    build(&[]);
    // First a verify build: no run has kept anything under verify yet, so
    // only the default build's entry could answer it.
    let said = build(&verify);
    assert!(said.contains("lsc build: cache miss"), "a verify build took a default build's entry:\n{said}");
    // Then, in a fresh cache, a verify run after a default build.
    let other = Case::new("verify-build-run");
    other.write("main.lsc", "fn main[log]():\n  log(\"hi\")\n");
    other.age();
    let mut command = Command::new(own_lsc());
    command.args(["build", "main.lsc", "-o", "out"]);
    let built = other.run_command(command, &other.work, &[NOT_CI], &["build"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let said = run_with(&other, &["main.lsc"], &verify, "hi\n");
    assert!(
        said.contains("lsc run: cache miss\n") && !said.contains("lsc run: cache hit\n"),
        "a verify run took a default build's executable:\n{said}"
    );
}

/// A file moved into another's place keeps its own time, but its folder's
/// is new, and while it is, no manifest is kept. Made while a load ran and
/// undone after it, such a move would otherwise leave a manifest whose
/// states are the first file's naming the entry of the second's text.
/// No test can land a move
/// inside the load, so this shows the rule that sees one.
#[test]
fn a_file_moved_into_place_keeps_no_manifest_while_its_folder_is_new() {
    let case = Case::new("moved");
    case.write("main.lsc", &printing("one"));
    case.age();
    case.expect(&["main.lsc"], "one\n", "cache miss");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    // Text two, an hour old, moved over the path; the first file kept.
    std::fs::rename(case.path("main.lsc"), case.path("one.keep")).unwrap();
    case.write("two.lsc", &printing("two"));
    std::fs::rename(case.path("two.lsc"), case.path("main.lsc")).unwrap();
    // The folder's time set ahead, so a slow start can't age it.
    let ahead = SystemTime::now() + Duration::from_secs(30);
    std::fs::File::open(&case.work).unwrap().set_modified(ahead).unwrap();
    let moved = case.expect(&["main.lsc"], "two\n", "cache miss");
    assert!(moved.contains("no manifest kept: a folder changed within 2 s of the load: .\n"), "{moved}");
    let again = case.expect(&["main.lsc"], "two\n", "cache hit");
    assert!(again.contains("no manifest kept: a folder changed within 2 s of the load: .\n"), "{again}");
    aged(&case.work);
    let kept = case.expect(&["main.lsc"], "two\n", "cache hit");
    assert!(kept.contains("lsc run: manifest kept\n"), "{kept}");
    case.expect(&["main.lsc"], "two\n", "manifest hit");
    // The first file moved back, with its own inode and time: a miss of
    // the manifest, a hit of its entry.
    std::fs::rename(case.path("main.lsc"), case.path("two.keep")).unwrap();
    std::fs::rename(case.path("one.keep"), case.path("main.lsc")).unwrap();
    aged(&case.work);
    case.expect(&["main.lsc"], "one\n", "cache hit");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
}

/// A read-overrides list beside the program as a link that leads nowhere
/// is no list, and a manifest holds it so. Once the link leads where it
/// cannot be read, here through a loop of links, the load refuses the run,
/// and the manifest sees the change.
#[test]
fn a_link_that_now_leads_where_it_cannot_be_read_is_no_hit() {
    let case = Case::new("unreadable");
    case.write("main.lsc", &printing("one"));
    case.link("catalog-read-overrides.toml", "loop/list.toml");
    case.age();
    let kept = case.expect(&["main.lsc"], "one\n", "cache miss");
    assert!(kept.contains("lsc run: manifest kept\n"), "{kept}");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    case.link("loop", "loop");
    let refused = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[]);
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        !said.contains("manifest hit")
            && said.contains("manifest stale: catalog-read-overrides.toml changed"),
        "{said}"
    );
    std::fs::remove_file(case.path("loop")).unwrap();
    case.expect(&["main.lsc"], "one\n", "manifest hit");
}

#[test]
fn a_change_to_a_linked_programs_files_or_folders_is_a_miss() {
    let case = Case::new("linked");
    case.write("app/main.lsc", "import util\n\nfn main[log]():\n  log(util.greet())\n");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"one\"\n");
    let words = ["app/main.lsc"];
    case.age();
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    // An edit to the module the program imports.
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"two\"\n");
    case.expect(&words, "two\n", "cache miss");
    case.expect(&words, "two\n", "manifest hit");
    // A new file in the module's folder, which the module now holds; then
    // that file removed, and back.
    case.write("app/util/b.lsc", "pub fn other() -> str:\n  \"other\"\n");
    aged(&case.path("app/util"));
    case.expect(&words, "two\n", "cache miss");
    case.expect(&words, "two\n", "manifest hit");
    let b = std::fs::read_to_string(case.path("app/util/b.lsc")).unwrap();
    std::fs::remove_file(case.path("app/util/b.lsc")).unwrap();
    aged(&case.path("app/util"));
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    case.write("app/util/b.lsc", &b);
    aged(&case.path("app/util"));
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // A folder of its own `lsc/` beside the program: the `lsc` library is no
    // longer the one lsc carries (modules.lsc, `commandPackagesFor`).
    std::fs::create_dir_all(case.path("app/lsc")).unwrap();
    aged(&case.path("app/lsc"));
    aged(&case.path("app"));
    let local = case.run_in(own_lsc(), &case.work, &words, &[]);
    let said = text(&local.stderr);
    assert!(!said.contains("manifest hit") && said.contains("lsc run: cache miss"), "{said}");
    std::fs::remove_dir(case.path("app/lsc")).unwrap();
    aged(&case.path("app"));
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // The folder itself as the source: another manifest, but the same
    // files under the same names, so the same entry.
    case.expect(&["app"], "two\n", "cache hit");
    case.expect(&["app"], "two\n", "manifest hit");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"too\"\n");
    case.expect(&["app"], "too\n", "cache miss");
    case.expect(&["app"], "too\n", "manifest hit");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"two\"\n");
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // The same program run from its own folder, whose packages' folder is
    // the working directory: another manifest, but the same files under the
    // same names from the program's folder, so the same entry.
    let app = case.path("app");
    case.expect_with(own_lsc(), &app, &["main.lsc"], "two\n", "cache hit");
    case.expect_with(own_lsc(), &app, &["main.lsc"], "two\n", "manifest hit");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"won\"\n");
    case.expect_with(own_lsc(), &app, &["main.lsc"], "won\n", "cache miss");
    case.expect_with(own_lsc(), &app, &["main.lsc"], "won\n", "manifest hit");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"two\"\n");
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // A deps.lsc beside the program: its dependency is another name the
    // program's modules see.
    case.write("helper/helper.lsc", "pub fn nine() -> int:\n  9\n");
    case.write("app/deps.lsc", "[\n  Dep(name: \"helper\", path: \"../helper\")\n]\n");
    aged(&case.path("app"));
    let listed = case.run_in(own_lsc(), &case.work, &words, &[]);
    let said = text(&listed.stderr);
    assert!(!said.contains("manifest hit") && said.contains("lsc run: cache miss"), "{said}");
    // The program's own folder asks of no source the load did not read,
    // but a deps.lsc there keeps its word, as the load reads it wherever
    // it is (run_manifest.lsc, `alwaysAsked`).
    let with_deps = newest_manifest(&case);
    assert!(asked_in(&with_deps, "app", "deps.lsc"), "deps.lsc is not asked of:\n{with_deps}");
    std::fs::remove_file(case.path("app/deps.lsc")).unwrap();
    aged(&case.path("app"));
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // A `--dep` dependency, edited.
    case.write("app2/main.lsc", "import helper\n\nfn main[log]():\n  log(helper.nine().text())\n");
    let dep_words = ["--dep", "helper=helper", "app2/main.lsc"];
    case.expect(&dep_words, "9\n", "cache miss");
    case.expect(&dep_words, "9\n", "manifest hit");
    case.write("helper/helper.lsc", "pub fn nine() -> int:\n  8\n");
    case.expect(&dep_words, "8\n", "cache miss");
    case.expect(&dep_words, "8\n", "manifest hit");
    // In a dependency, which may hold links, a link that leads nowhere,
    // which the module skips, so the key is the same; then a file where it
    // leads, outside every folder the manifest lists, which the module now
    // holds.
    case.link("helper/c.lsc", "../later.lsc");
    case.expect(&dep_words, "8\n", "cache hit");
    case.expect(&dep_words, "8\n", "manifest hit");
    case.write("later.lsc", "pub fn seven() -> int:\n  7\n");
    case.expect(&dep_words, "8\n", "cache miss");
    case.expect(&dep_words, "8\n", "manifest hit");
    // `c.lsc` leads to `later.lsc` in `work`, a folder no `dir` block
    // lists, so the manifest asks of every folder (`askedOnly`'s fallback):
    // even the lone program's own `main.lsc` in `app2` keeps its word.
    let fallback = newest_manifest(&case);
    assert!(asked_in(&fallback, "app2", "main.lsc"), "no fallback:\n{fallback}");
    // A listed file the program never reads, which this user cannot read
    // (mode 000), still hits: the manifest
    // keeps its state, and, since it is in a folder the load reads no
    // source from, no word for it, so a hit does not open it.
    use std::os::unix::fs::PermissionsExt;
    case.write("app/unused/zz.lsc", "pub fn z() -> int:\n  0\n");
    let zz = case.path("app/unused/zz.lsc");
    std::fs::set_permissions(&zz, std::fs::Permissions::from_mode(0o000)).unwrap();
    case.expect(&words, "two\n", "cache hit");
    case.expect(&words, "two\n", "manifest hit");
    // The load opens no source in app/unused and looks for no module
    // there, so the manifest lists nothing of it (run_manifest.lsc,
    // `packageWalk`) and a hit never opens zz.lsc. util's files,
    // which the load reads, keep their word.
    let newest = newest_manifest(&case);
    assert!(!newest.lines().any(|l| l.ends_with("\tzz.lsc")), "zz.lsc is listed:\n{newest}");
    assert!(newest.lines().any(|l| l.ends_with(" readable\ta.lsc")), "a.lsc is not asked of:\n{newest}");
    std::fs::set_permissions(&zz, std::fs::Permissions::from_mode(0o644)).unwrap();
}

/// The newest manifest in `case`'s run cache.
fn newest_manifest(case: &Case) -> String {
    let run = case.cache.join("lsc").join("run");
    let newest = std::fs::read_dir(&run)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "manifest"))
        .max_by_key(|path| modified(path))
        .expect("no manifest");
    std::fs::read_to_string(newest).unwrap()
}

/// A manifest asks only of the sources in folders the load read one from
/// (run_manifest.lsc, `askedOnly`): a module's file and its file marked
/// for another target keep ` readable`, a file of an unrelated folder
/// keeps none. That is what this test holds. Each of the module's files,
/// and the program's own, made unreadable is then no hit, but mode 000
/// changes the file's state too, so that miss comes from the state, not
/// the word; no test here takes away the right to read and leaves the
/// state (an access list on macOS, Landlock on Linux). Not as root, who
/// opens files of mode 000.
#[test]
fn a_manifest_asks_of_the_sources_in_folders_the_load_read() {
    use std::os::unix::fs::PermissionsExt;
    let case = Case::new("unreadable-read");
    // In a folder of its own, as the linked test's program is: the folder
    // that holds the program's is watched, and `work`'s parent gets the
    // cache folder.
    case.write("app/main.lsc", "import util\n\nfn main[log]():\n  log(util.greet())\n");
    case.write("app/util/a.lsc", "pub fn greet() -> str:\n  \"one\"\n");
    case.write("app/util/n.node.lsc", "pub fn onNode() -> int:\n  1\n");
    case.write("app/other/z.lsc", "pub fn z() -> int:\n  0\n");
    case.age();
    let words = ["app/main.lsc"];
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    let newest = newest_manifest(&case);
    assert!(newest.lines().any(|l| l.ends_with(" readable\ta.lsc")), "{newest}");
    assert!(newest.lines().any(|l| l.ends_with(" readable\tn.node.lsc")), "{newest}");
    // app/other holds no module the program loads and is on no module's
    // path, so the manifest lists nothing of it.
    assert!(!newest.lines().any(|l| l.ends_with("\tz.lsc")), "{newest}");
    for name in ["app/util/a.lsc", "app/util/n.node.lsc", "app/main.lsc"] {
        let path = case.path(name);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&path).is_ok() {
            eprintln!("this user opens files of mode 000 (root?): not checking {name}");
        } else {
            let said = text(&case.run_in(own_lsc(), &case.work, &words, &[]).stderr);
            no_hit(&said);
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        // A mode change is a state change too: the next run loads again,
        // then hits.
        case.age();
        let _ = case.run_in(own_lsc(), &case.work, &words, &[]);
        case.expect(&words, "one\n", "manifest hit");
    }
}

#[test]
fn a_dependency_or_module_reached_through_a_link_that_moves_is_a_miss() {
    let case = Case::new("moved-links");
    // deps.lsc names `../via/../helper`; `via` leads to `v1/child`, so the
    // file system finds `v1/helper` (modules.lsc, `folderDeps`). Then `via`
    // leads to `v2/child`, and the same deps.lsc finds `v2/helper`.
    case.write("v1/child/keep.txt", "");
    case.write("v1/helper/helper.lsc", "pub fn which() -> int:\n  1\n");
    case.write("v2/child/keep.txt", "");
    case.write("v2/helper/helper.lsc", "pub fn which() -> int:\n  2\n");
    case.write("app/deps.lsc", "[\n  Dep(name: \"helper\", path: \"../via/../helper\")\n]\n");
    case.write("app/main.lsc", "import helper\n\nfn main[log]():\n  log(helper.which().text())\n");
    case.link("via", "v1/child");
    case.age();
    let words = ["app/main.lsc"];
    case.expect(&words, "1\n", "cache miss");
    case.expect(&words, "1\n", "manifest hit");
    // An edit inside the dependency that deps.lsc names.
    case.write("v1/helper/helper.lsc", "pub fn which() -> int:\n  3\n");
    case.expect(&words, "3\n", "cache miss");
    case.expect(&words, "3\n", "manifest hit");
    case.link("via", "v2/child");
    case.expect(&words, "2\n", "cache miss");
    case.expect(&words, "2\n", "manifest hit");
    // A `--dep` folder whose link `alias` leads to itself, so `h/alias`
    // is a module of its files; then to another folder that holds a hard
    // link to the same file and one more, which the module now holds.
    case.write("h/a.lsc", "pub fn one() -> int:\n  1\n");
    case.link("h/alias", ".");
    case.write("app2/main.lsc", "import h/alias\n\nfn main[log]():\n  log(alias.one().text())\n");
    aged(&case.path("h"));
    let alias_words = ["--dep", "h=h", "app2/main.lsc"];
    case.expect(&alias_words, "1\n", "cache miss");
    case.expect(&alias_words, "1\n", "manifest hit");
    // The load reads `h/alias/a.lsc`, the walk lists that folder once, as
    // `h`: the manifest still asks of `a.lsc` (`askedFolders` matches
    // folders by real path).
    let newest = newest_manifest(&case);
    assert!(newest.lines().any(|l| l.ends_with(" readable\ta.lsc")), "a.lsc is not asked of:\n{newest}");
    std::fs::create_dir_all(case.path("other")).unwrap();
    std::fs::hard_link(case.path("h/a.lsc"), case.path("other/a.lsc")).unwrap();
    case.write("other/b.lsc", "pub fn two() -> int:\n  2\n");
    aged(&case.path("other"));
    case.link("h/alias", "../other");
    aged(&case.path("h"));
    case.expect(&alias_words, "1\n", "cache miss");
    case.expect(&alias_words, "1\n", "manifest hit");
}

#[test]
fn a_folder_that_may_be_read_and_not_searched_still_hits() {
    use std::os::unix::fs::PermissionsExt;
    // A folder program with an empty folder of mode 0400: `fs.listInfo`
    // lists it, but a held handle's `d.list` opens "." in it again, which
    // needs the right to search it; the hit lists it by its path then
    // (run_manifest.lsc, `dirBlock`). Not as root, who searches any folder.
    let case = Case::new("read-not-search");
    case.write("app/main.lsc", &printing("one"));
    std::fs::create_dir_all(case.path("app/empty")).unwrap();
    case.age();
    let empty = case.path("app/empty");
    std::fs::set_permissions(&empty, std::fs::Permissions::from_mode(0o400)).unwrap();
    aged(&case.path("app"));
    case.expect(&["app"], "one\n", "cache miss");
    case.expect(&["app"], "one\n", "manifest hit");
    case.expect(&["app"], "one\n", "manifest hit");
    std::fs::set_permissions(&empty, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `--dep` folder reached through a link, whose folder is renamed and the
/// link pointed at it by its new name: the same files, by another real
/// path, which the load reads them by and checks (modules.lsc,
/// `clearRealPath`). A miss of the manifest. The program's folder is its own repository
/// (`app/.git`), so on any host none names the dependency: its file is
/// named `h/h.lsc` wherever it really is, the bytes and the run key stay,
/// and the slow way hits. Its twin below, with a repository that names the dependency,
/// misses the entry too.
#[test]
fn a_folder_that_now_has_another_real_path_is_a_miss_of_the_manifest() {
    let case = Case::new("real-path");
    real_path_move(&case, "app/.git", "cache hit");
}

/// The twin of the test above, with the repository's root above `work`, so
/// the repository names the dependency by its real path from that root:
/// the move changes the name, the run key with it, and the entry misses
/// too.
#[test]
fn a_folder_a_repository_names_that_now_has_another_real_path_is_a_miss_of_the_entry() {
    let case = Case::new("real-path-repo");
    std::fs::create_dir_all(case_dir(&case).join(".git")).unwrap();
    real_path_move(&case, "", "cache miss");
}

/// `h=alias/dep` with `alias` a link to `v1`, run twice, then `v1` renamed
/// `v2` and `alias` pointed at it: the run after the move is `moved` (a
/// slow-way `cache hit` or a `cache miss`) with a stale manifest, and the
/// next a manifest hit. `git`, when not empty, is a `.git` folder made
/// under `work` before the first run.
fn real_path_move(case: &Case, git: &str, moved: &str) {
    case.write("v1/dep/h.lsc", "pub fn which() -> int:\n  1\n");
    case.link("alias", "v1");
    case.write("app/main.lsc", "import h\n\nfn main[log]():\n  log(h.which().text())\n");
    if !git.is_empty() {
        std::fs::create_dir_all(case.path(git)).unwrap();
    }
    case.age();
    let words = ["--dep", "h=alias/dep", "app/main.lsc"];
    case.expect(&words, "1\n", "cache miss");
    case.expect(&words, "1\n", "manifest hit");
    std::fs::rename(case.path("v1"), case.path("v2")).unwrap();
    case.link("alias", "v2");
    let said = case.expect(&words, "1\n", moved);
    assert!(said.contains("lsc run: manifest stale: "), "{said}");
    case.expect(&words, "1\n", "manifest hit");
}

/// A `.git` made above a program renames its files beside the folder in
/// its traces (modules.lsc, `placeRootsOf`), so the manifest, which lists
/// whether each `.git` the load looks for is there (run_manifest.lsc,
/// `gitLines`), is stale and the run is a miss; a write inside that `.git`,
/// as git's own index writes are, changes nothing: still a manifest hit.
#[test]
fn a_git_made_above_a_program_is_a_miss_and_a_write_inside_it_is_not() {
    let case = Case::new("git-above");
    case.write("dep/h.lsc", "pub error struct Bad:\n  n: int\n\npub fn fails() -> int | Bad:\n  Bad(n: 1)\n");
    case.write(
        "app/main.lsc",
        "import h\n\nfn main[log]():\n  r = h.fails()\n  if r is h.Bad:\n    for place in r.trace(): log(place)\n",
    );
    case.age();
    let words = ["--dep", "h=dep", "app/main.lsc"];
    // The `.git` goes above `work`, so the name changes whatever is above:
    // from the anchor `work` (`dep/h.lsc`) where no repository holds the
    // target folder, or from that repository's root, to `work/dep/h.lsc`.
    let git = case_dir(&case).join(".git");
    let after = "h::fails (work/dep/h.lsc:5)\n";
    let first = case.run_in(own_lsc(), &case.work, &words, &[]);
    let first_said = text(&first.stderr);
    assert!(
        first_said.contains("lsc run: cache miss\n") && first_said.contains("manifest kept"),
        "{first_said}"
    );
    let before = text(&first.stdout);
    assert!(before.starts_with("h::fails (") && before != after, "the name before: {before}");
    case.expect(&words, &before, "manifest hit");
    std::fs::create_dir_all(&git).unwrap();
    case.age();
    let made = case.expect(&words, after, "cache miss");
    assert!(made.contains("lsc run: manifest stale: "), "{made}");
    case.expect(&words, after, "manifest hit");
    std::fs::write(git.join("index"), "an index write").unwrap();
    case.expect(&words, after, "manifest hit");
    let _ = std::fs::remove_dir_all(&git);
}

#[test]
fn a_program_of_packages_keeps_no_manifest() {
    let case = Case::new("packages");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_n9/package");
    for part in ["app/package.lsc", "app/main.lsc", "app/package.lock", "util/package.lsc", "util/util.lsc"] {
        case.write(part, &std::fs::read_to_string(fixture.join(part)).unwrap());
    }
    let words = ["--dev", "app"];
    let out = "2\n0\n7\nnone\n";
    case.age();
    case.expect(&words, out, "cache miss");
    let again = case.expect(&words, out, "cache hit");
    assert!(again.contains("no manifest kept: a program of packages"), "{again}");
    // An edit to the dependency, or to the lock: never a manifest hit, as
    // none is kept.
    let util = std::fs::read_to_string(case.path("util/util.lsc")).unwrap();
    case.write("util/util.lsc", &format!("{util}\npub fn extra() -> int:\n  1\n"));
    let edited = text(&case.run_in(own_lsc(), &case.work, &words, &[]).stderr);
    no_hit(&edited);
    let lock = std::fs::read_to_string(case.path("app/package.lock")).unwrap();
    case.write("app/package.lock", &format!("{lock}\n"));
    let relocked = text(&case.run_in(own_lsc(), &case.work, &words, &[]).stderr);
    assert!(!relocked.contains("manifest hit"), "{relocked}");
}

#[test]
fn verify_catches_the_edit_the_states_cannot_see() {
    let case = Case::new("verify");
    case.write("main.lsc", &printing("one"));
    case.age();
    case.expect(&["main.lsc"], "one\n", "cache miss");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    // The same size, written in place, with the old time put back: the
    // one change a hit cannot see (docs/script-mode.md, "The build cache").
    let main = case.path("main.lsc");
    let when = modified(&main);
    std::fs::write(&main, printing("two")).unwrap();
    std::fs::File::open(&main).unwrap().set_modified(when).unwrap();
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    let verified = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[("LSC_RUN_CACHE", "verify")]);
    let said = text(&verified.stderr);
    assert_eq!(verified.status.code(), Some(1), "{said}");
    assert!(said.contains("LSC_RUN_CACHE=verify: the run cache's manifest named the entry"), "{said}");
    assert_eq!(text(&verified.stdout), "");
    // Verify on an unchanged program runs it, by the slow way.
    aged(&main);
    case.expect(&["main.lsc"], "two\n", "cache miss");
    let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[("LSC_RUN_CACHE", "verify")]);
    let said = text(&output.stderr);
    assert_eq!((output.status.code(), text(&output.stdout).as_str()), (Some(0), "two\n"), "{said}");
    assert!(!said.contains("manifest hit") && said.contains("lsc run: cache hit\n"), "{said}");
}

/// The build caches' modes, `LSC_LOWER_CACHE`, `LSC_LINK_CACHE` and
/// `LSC_CHECK_CACHE`, are read before any hit: one that is not a mode is refused on a manifest hit and on a hit
/// of the slow way, as a miss's build refuses it, and `off` or `verify`
/// runs without the run cache, so the build the run makes honours it
/// (run.lsc, `runCacheModes`). Such a run neither reads nor writes the
/// cache: the next run without them hits as before.
#[test]
fn a_cache_mode_is_read_before_any_hit() {
    let case = Case::new("modes");
    case.write("main.lsc", &printing("one"));
    case.age();
    case.expect(&["main.lsc"], "one\n", "cache miss");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    let refused = |extra: &[(&str, &str)], name: &str| {
        let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], extra);
        let said = text(&output.stderr);
        assert_eq!((output.status.code(), text(&output.stdout).as_str()), (Some(1), ""), "{name}: {said}");
        assert!(said.contains(&format!("error: {name}=verfy is not a mode of lsc's ")), "{name}: {said}");
        no_hit(&said);
    };
    for name in ["LSC_LOWER_CACHE", "LSC_LINK_CACHE", "LSC_CHECK_CACHE", "LSC_SOURCES_CACHE"] {
        refused(&[(name, "verfy")], name);
        // Refused with the run cache off too, as `lsc build` refuses it
        // with the build cache off.
        refused(&[(name, "verfy"), ("LSC_RUN_CACHE", "off")], name);
    }
    for name in ["LSC_LOWER_CACHE", "LSC_LINK_CACHE", "LSC_CHECK_CACHE", "LSC_SOURCES_CACHE"] {
        for mode in ["off", "verify"] {
            let output = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[(name, mode)]);
            let said = text(&output.stderr);
            assert_eq!(
                (output.status.code(), text(&output.stdout).as_str()),
                (Some(0), "one\n"),
                "{name}={mode}: {said}"
            );
            assert!(said.contains(&format!("lsc run: cache off: {name}={mode}\n")), "{name}={mode}: {said}");
            no_hit(&said);
            assert!(!said.contains("manifest kept"), "{name}={mode}: {said}");
        }
    }
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    // A hit of the slow way: the manifest gone, the entry kept.
    for entry in std::fs::read_dir(case.cache.join("lsc").join("run")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "manifest") {
            std::fs::remove_file(path).unwrap();
        }
    }
    refused(&[("LSC_LINK_CACHE", "verfy")], "LSC_LINK_CACHE");
    let off = case.run_in(own_lsc(), &case.work, &["main.lsc"], &[("LSC_LINK_CACHE", "off")]);
    let said = text(&off.stderr);
    assert_eq!((off.status.code(), text(&off.stdout).as_str()), (Some(0), "one\n"), "{said}");
    no_hit(&said);
    case.expect(&["main.lsc"], "one\n", "cache hit");
}

#[test]
fn a_cut_manifest_is_none() {
    let case = Case::new("cut");
    case.write("main.lsc", &printing("one"));
    case.age();
    case.expect(&["main.lsc"], "one\n", "cache miss");
    case.expect(&["main.lsc"], "one\n", "manifest hit");
    let run = case.cache.join("lsc").join("run");
    let manifest = std::fs::read_dir(&run)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|e| e == "manifest"))
        .expect("a manifest");
    let whole = std::fs::read_to_string(&manifest).unwrap();
    // Its version and key alone, with no line of what it checks, sealed
    // again so its text is what is read (cache.lsc, `cacheSealedText`).
    let head: Vec<&str> = whole.lines().take(2).collect();
    std::fs::write(&manifest, format!("{}\n", head.join("\n"))).unwrap();
    cache_seal::reseal_record(&manifest);
    let said = case.expect(&["main.lsc"], "one\n", "cache hit");
    assert!(said.contains("manifest stale: cut short"), "{said}");
    // Its version, key and end, whole, but with no file to check: none either.
    std::fs::write(&manifest, format!("{}\nend 2\n", head.join("\n"))).unwrap();
    cache_seal::reseal_record(&manifest);
    let said = case.expect(&["main.lsc"], "one\n", "cache hit");
    assert!(said.contains("manifest stale: it checks no file"), "{said}");
}

/// The manifest of a run of `main.lsc`, kept again after an edit, whose
/// `key` line is then forged to name the entry of the text before the
/// edit, still kept, as a confined program could write it through a hard
/// link it holds (`forge`): a hit would run the old program for the new
/// text. The run loads its sources instead and runs the new text's
/// program: the forged manifest is no hit (run_manifest.lsc, `manifestKey`,
/// which reads a manifest only where its seal holds its bytes and it has
/// one name).
fn forged_manifest_is_none(name: &str, forge: impl Fn(&Path, &str)) {
    let case = Case::new(name);
    let run = case.cache.join("lsc").join("run");
    let manifest = || -> PathBuf {
        let found: Vec<PathBuf> = std::fs::read_dir(&run)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "manifest"))
            .collect();
        assert_eq!(found.len(), 1, "main.lsc's manifest: {found:?}");
        found[0].clone()
    };
    let key_of = |path: &Path| {
        let whole = std::fs::read_to_string(path).unwrap();
        whole.lines().nth(1).unwrap().strip_prefix("key ").unwrap().to_string()
    };
    case.write("main.lsc", &printing("old"));
    case.age();
    case.expect(&["main.lsc"], "old\n", "cache miss");
    let old_key = key_of(&manifest());
    case.write("main.lsc", &printing("new"));
    case.age();
    case.expect(&["main.lsc"], "new\n", "cache miss");
    case.expect(&["main.lsc"], "new\n", "manifest hit");
    let kept = manifest();
    let whole = std::fs::read_to_string(&kept).unwrap();
    let new_key = key_of(&kept);
    assert_ne!(old_key, new_key, "the edit keyed the same");
    let forged = whole.replacen(&format!("key {new_key}\n"), &format!("key {old_key}\n"), 1);
    assert_ne!(forged, whole);
    assert_eq!(forged.len(), whole.len(), "the forged manifest keeps its size");
    forge(&kept, &forged);
    let said = case.expect(&["main.lsc"], "new\n", "cache hit");
    assert!(said.contains("manifest stale: not as lsc kept it"), "{said}");
}

/// A manifest written in place through a hard link that is still there:
/// two names, and bytes its seal doesn't hold.
#[test]
fn a_manifest_forged_through_a_link_is_none() {
    forged_manifest_is_none("forged-link", |manifest, forged| {
        let link = manifest.with_extension("outside");
        std::fs::hard_link(manifest, &link).unwrap();
        std::fs::write(&link, forged).unwrap();
    });
}

/// A manifest written through a descriptor opened on a hard link that was
/// removed before the write: one name again, so only its seal tells.
#[test]
fn a_manifest_forged_through_a_held_descriptor_is_none() {
    forged_manifest_is_none("forged-held", |manifest, forged| {
        use std::io::{Seek, Write};
        let link = manifest.with_extension("outside");
        std::fs::hard_link(manifest, &link).unwrap();
        let mut held = std::fs::OpenOptions::new().write(true).open(&link).unwrap();
        std::fs::remove_file(&link).unwrap();
        held.seek(std::io::SeekFrom::Start(0)).unwrap();
        held.write_all(forged.as_bytes()).unwrap();
    });
}

/// `LIMIT` leaves the costliest runs room on a loaded CI host with two
/// threads per core (`cpu_limit::LOADED_SMT_FACTOR`), where a fixed limit
/// failed other suites' builds and checks (compiler_lsc_gaps' and
/// compiler_lsc_check_jobs' suites, Nov 11 2026).
#[test]
fn the_limit_leaves_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        LIMIT >= QUIET_LARGEST * factor,
        "LIMIT is {LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST:?} the costliest run takes alone"
    );
}

/// The run's own file is told from the files the load reads by its real
/// path, not by how its path is written (run_manifest.lsc,
/// `askedFolders`):
/// from `work`, `.//<dep>/main.lsc` is `work/<dep>/main.lsc`, not the
/// `--dep` folder's own `main.lsc` at `<dep>`, which the load reads as the
/// module `h`, so the manifest still asks of that one.
#[test]
fn a_dependency_file_named_like_the_run_s_own_is_still_asked_of() {
    let case = Case::new("own-file-by-real-path");
    let dep = case.path("dep");
    case.write("dep/main.lsc", "pub fn one() -> int:\n  1\n");
    let dep_text = dep.to_str().unwrap().to_string();
    let inner = dep_text.trim_start_matches('/');
    let entry = format!("{inner}/main.lsc");
    case.write(&entry, "import h\n\nfn main[log]():\n  log(h.one().text())\n");
    case.age();
    let dep_flag = format!("h={dep_text}");
    let shown = format!(".//{entry}");
    let words = ["--dep", dep_flag.as_str(), shown.as_str()];
    case.expect(&words, "1\n", "cache miss");
    case.expect(&words, "1\n", "manifest hit");
    let newest = newest_manifest(&case);
    // The `dir` block of the dependency's folder, by the path `--dep` gave.
    let mut block = false;
    let mut asked = false;
    for line in newest.lines() {
        if let Some(rest) = line.strip_prefix("dir ") {
            block = rest.split('\t').nth(1) == Some(dep_text.as_str());
            continue;
        }
        if block && line.ends_with(" readable\tmain.lsc") {
            asked = true;
        }
    }
    assert!(asked, "the dependency's main.lsc is not asked of:\n{newest}");
}

/// Whether `manifest`'s `dir` block of the folder `dir`, as the walk named
/// it, holds `name` with ` readable`.
fn asked_in(manifest: &str, dir: &str, name: &str) -> bool {
    let mut block = false;
    for line in manifest.lines() {
        if let Some(rest) = line.strip_prefix("dir ") {
            block = rest.split('\t').nth(1) == Some(dir);
            continue;
        }
        if block && line.ends_with(&format!(" readable\t{name}")) {
            return true;
        }
    }
    false
}

/// A manifest lists the folders the load looks at, each by itself
/// (run_manifest.lsc, `packageWalk`): the package's folder, each module's
/// folder and each folder on the way down to one. A name anywhere else
/// cannot change the load, so a hit still takes the entry, however many
/// names the tree holds; one in a listed folder, a module file taken out
/// and a folder on a module's path put in another's place are misses, so
/// no hit runs old code.
#[test]
fn a_name_off_every_module_path_still_hits_and_one_on_a_path_is_a_miss() {
    let case = Case::new("paths");
    let dir = case_dir(&case);
    let _removed = Removed(dir);
    case.write("app/main.lsc", "import deep/inner\n\nfn main[log]():\n  log(inner.say())\n");
    case.write("app/deep/inner/a.lsc", "pub fn say() -> str:\n  \"one\"\n");
    case.write("app/deep/other/b.lsc", "pub fn b() -> int:\n  0\n");
    case.write("app/off/c.lsc", "pub fn c() -> int:\n  0\n");
    let words = ["app/main.lsc"];
    case.age();
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    // Names in folders the load neither reads nor passes through: a new
    // module beside an unread one, and 30,000 names in a folder of their
    // own, which no cap counts. Each folder that changed is aged by itself:
    // `case.age()` would give the program's own file a new time too.
    case.write("app/off/d.lsc", "pub fn d() -> int:\n  0\n");
    case.write("app/deep/other/e.lsc", "pub fn e() -> int:\n  0\n");
    let many = case.path("app/off/many");
    std::fs::create_dir_all(&many).unwrap();
    for n in 0..30_000 {
        std::fs::write(many.join(format!("n{n}.lsc")), "").unwrap();
    }
    age_under(&case.path("app/off"));
    case.expect(&words, "one\n", "manifest hit");
    let kept = newest_manifest(&case);
    assert!(!kept.contains("n29999.lsc") && !kept.contains("\td.lsc"), "off-path names listed:\n{kept}");
    // A new file in the module's folder: the module now holds it.
    case.write("app/deep/inner/f.lsc", "pub fn f() -> int:\n  0\n");
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    // That file taken out again: the entry of before, not the manifest's.
    std::fs::remove_file(case.path("app/deep/inner/f.lsc")).unwrap();
    aged(&case.path("app/deep/inner"));
    case.expect(&words, "one\n", "cache hit");
    case.expect(&words, "one\n", "manifest hit");
    // The folder on the module's path renamed, and another put in its place
    // whose module says something else.
    std::fs::rename(case.path("app/deep"), case.path("app/deep_old")).unwrap();
    case.write("app/deep/inner/a.lsc", "pub fn say() -> str:\n  \"two\"\n");
    case.age();
    case.expect(&words, "two\n", "cache miss");
    case.expect(&words, "two\n", "manifest hit");
}

/// A case's folder, removed when this goes out of scope, failed or not
/// (`drop` runs as a panic unwinds). The off-path case writes 30,000
/// files, and CI's lanes keep `CARGO_TARGET_TMPDIR` from one run to the
/// next, where `Case::new` removes only a folder of its own pid.
struct Removed(PathBuf);

impl Drop for Removed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder `Case::new` made for `case`: `work` and `cache` are in it.
fn case_dir(case: &Case) -> PathBuf {
    case.work.parent().unwrap().to_path_buf()
}

/// The guard against a stale hit: a loader probe added in a folder the manifest does not
/// list would be a silent stale hit, as the manifest lists only the
/// folders the load looks at (`packageWalk`). So each fixture program (a
/// lone file, a folder, a `--dep` and a deps.lsc dependency) runs once
/// under `strace -f`, a miss that keeps a manifest, and every path in the
/// work folder that the run opens, stats, reads a link of or lists must be
/// one the manifest answers for (`covered`). A new probe anywhere in the
/// loader in a folder the manifest does not list then fails here by the
/// path it names; for a lone file that imports nothing and names no
/// dependency, only one in its folder that the snapshot does not already
/// look at (`lone_extras`).
/// The whole run is traced, not only the load: lsc's cache, its binary
/// and home, /proc and the program's child are all outside the work
/// folder, and so out of scope, so nothing needs cutting.
#[test]
fn every_path_the_load_probes_in_the_work_folder_is_one_the_manifest_lists() {
    // The checker finds a probe outside what the manifest lists: a file in
    // a folder that is not listed, which the run below never looks at.
    // Each line's kind: a descriptor's folder and a path, a path alone
    // and relative (from the run's folder), a listing of a folder that is
    // a name in a listed one, a call strace cut in two, and a listing of
    // the work folder itself. The names in the listed folder are not.
    let probe = "1 openat(AT_FDCWD</w>, \"app/off/c.lsc\", O_RDONLY) = 3</w/app/off/c.lsc>\n\
                 2 readlink(\"off/x\", 0x7ffd, 10) = -1 ENOENT (No such file or directory)\n\
                 3 getdents64(5</w/app/off>, 0x7ffd /* 2 entries */, 4096) = 48\n\
                 4 openat(AT_FDCWD</w>, \"app/off/u.lsc\", O_RDONLY <unfinished ...>\n\
                 4 <... openat resumed>) = 6</w/app/off/u.lsc>\n\
                 5 getdents64(3</w>, 0x7ffd /* 4 entries */, 4096) = 96\n\
                 6 newfstatat(AT_FDCWD</w>, \"app/main.lsc\", {st_mode=S_IFREG|0644, ...}, 0) = 0\n\
                 6 access(\"app/new.toml\", R_OK) = -1 ENOENT (No such file or directory)\n\
                 7 symlinkat(\"app/main.lsc\", AT_FDCWD</w>, \"app/off/l\") = 0\n\
                 8 symlinkat(\"app/off/t\", 4</elsewhere>, \"x.id\") = 0\n\
                 9 symlink(\"app/off/s\", \"app/off/k\") = 0\n";
    let listed = Listed::of("dir 1\tapp\nfile 420 mine 1 1 1 1 readable\tmain.lsc\n", Path::new("/w"));
    assert_eq!(
        uncovered(probe, &listed, Path::new("/w")),
        [
            "app/off/c.lsc (openat)",
            "off/x (readlink)",
            "app/off (getdents64)",
            "app/off/u.lsc (openat)",
            ". (getdents64)",
            "app/off/l (symlinkat)",
            "app/off/k (symlink)"
        ]
    );
    // A lone file's folder (`lone_extras`): its listing and a stat of a
    // name in it are allowed, a listing of a folder in it is not.
    let mut lone = Listed::of("", Path::new("/w"));
    lone.extra_listings.push(PathBuf::from("/w/app"));
    lone.extras.extend(["/w/app", "/w/app/off"].map(PathBuf::from));
    let lone_probe = "1 getdents64(5</w/app>, 0x7ffd /* 4 entries */, 4096) = 96\n\
                      2 newfstatat(5</w/app>, \"off\", {st_mode=S_IFDIR|0755, ...}, 0) = 0\n\
                      3 getdents64(6</w/app/off>, 0x7ffd /* 2 entries */, 4096) = 48\n";
    assert_eq!(uncovered(lone_probe, &lone, Path::new("/w")), ["app/off (getdents64)"]);
    // strace is in the CI and build hosts' image (Nov 23 2026); a host
    // without it fails here, by name, rather than passing unchecked.
    let version = Command::new("strace").arg("-V").output();
    assert!(
        version.is_ok_and(|v| v.status.success()),
        "this test needs strace; install it (apt install strace)"
    );
    let fixtures: [Fixture; 5] = [
        (
            "lone",
            &[("app/main.lsc", "fn main[log]():\n  log(\"one\")\n"), ("app/off/c.lsc", "")],
            &["app/main.lsc"],
        ),
        (
            "folder",
            &[
                ("app/main.lsc", "import deep/inner\n\nfn main[log]():\n  log(inner.say())\n"),
                ("app/deep/inner/a.lsc", "pub fn say() -> str:\n  \"one\"\n"),
                ("app/deep/other/b.lsc", "pub fn b() -> int:\n  0\n"),
                ("app/off/c.lsc", "pub fn c() -> int:\n  0\n"),
            ],
            &["app"],
        ),
        (
            "dep",
            &[
                ("app/main.lsc", "import helper\n\nfn main[log]():\n  log(helper.say())\n"),
                ("helper/helper.lsc", "pub fn say() -> str:\n  \"one\"\n"),
                ("helper/off/c.lsc", "pub fn c() -> int:\n  0\n"),
            ],
            &["--dep", "helper=helper", "app/main.lsc"],
        ),
        (
            "deps-list",
            &[
                ("app/deps.lsc", "[\n  Dep(name: \"helper\", path: \"../helper\")\n]\n"),
                ("app/main.lsc", "import helper\n\nfn main[log]():\n  log(helper.say())\n"),
                ("helper/helper.lsc", "pub fn say() -> str:\n  \"one\"\n"),
                ("helper/off/c.lsc", "pub fn c() -> int:\n  0\n"),
            ],
            &["app/main.lsc"],
        ),
        (
            // A lone file that imports nothing but whose deps.lsc names a
            // dependency: linked, so its manifest keeps the packages
            // (run.lsc, `runSourcesWith`).
            "lone-listing",
            &[
                ("app/deps.lsc", "[\n  Dep(name: \"helper\", path: \"../helper\")\n]\n"),
                ("app/main.lsc", "fn main[log]():\n  log(\"one\")\n"),
                ("helper/helper.lsc", "pub fn say() -> str:\n  \"one\"\n"),
                ("helper/off/c.lsc", "pub fn c() -> int:\n  0\n"),
            ],
            &["app/main.lsc"],
        ),
    ];
    for (name, files, words) in fixtures {
        let case = Case::new(&format!("strace-{name}"));
        let _removed = Removed(case_dir(&case));
        for (path, text) in files {
            case.write(path, text);
        }
        case.age();
        let trace = case_dir(&case).join("trace");
        let mut command = Command::new("strace");
        command
            .args(["-f", "-y", "-qq", "--seccomp-bpf", "-e", "trace=%file,getdents64", "-o"])
            .arg(&trace)
            .arg("--")
            .arg(own_lsc())
            .arg("run")
            .args(words);
        let output = case.run_command(command, &case.work, &[], words);
        let said = text(&output.stderr);
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), "one\n"),
            "{name}:\n{said}"
        );
        assert!(said.contains("lsc run: cache miss\n") && said.contains("manifest kept"), "{name}:\n{said}");
        // The manifest the traced load kept is the one a later run takes.
        case.expect(words, "one\n", "manifest hit");
        let manifest = newest_manifest(&case);
        let work = std::fs::canonicalize(&case.work).unwrap();
        let traced = std::fs::read_to_string(&trace).unwrap();
        // The parse sees the load: the program's own file is among the
        // probes, so an empty or misread trace cannot pass.
        assert!(
            probes(&traced, &work).iter().any(|(p, _)| p.ends_with("app/main.lsc")),
            "{name}: no probe of app/main.lsc in the trace:\n{traced}"
        );
        let mut listed = Listed::of(&manifest, &work);
        if name == "lone" {
            lone_extras(&mut listed, &work.join("app"));
        }
        let outside = uncovered(&traced, &listed, &work);
        assert!(
            outside.is_empty(),
            "{name}: the load probed paths in the work folder that its manifest does not list, so a change there \
             would be a stale hit; list their folder in the manifest (run_manifest.lsc, `packageWalk`):\n  {}\n\
             manifest:\n{manifest}",
            outside.join("\n  ")
        );
    }
}

/// A fixture: its name, its files (path and text) and the run's words.
type Fixture<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str]);

/// What a manifest answers for: each folder it lists by itself (a `dir`
/// line with a count, whose names it holds), each name in one, and each
/// path it records outside the folders' blocks (its top-level `file`
/// lines), and of those the ones it records as absent.
struct Listed {
    folders: Vec<PathBuf>,
    names: Vec<PathBuf>,
    paths: Vec<PathBuf>,
    absent: Vec<PathBuf>,
    /// Paths the test allows beside the manifest, any call but a listing
    /// (`lone_extras`).
    extras: Vec<PathBuf>,
    /// Folders the test allows a listing of beside the manifest's.
    extra_listings: Vec<PathBuf>,
}

impl Listed {
    /// `manifest`'s lines, whose relative paths are from `work`.
    fn of(manifest: &str, work: &Path) -> Listed {
        let mut listed = Listed {
            folders: vec![],
            names: vec![],
            paths: vec![],
            absent: vec![],
            extras: vec![],
            extra_listings: vec![],
        };
        let mut block: Option<PathBuf> = None;
        for line in manifest.lines() {
            let Some((head, name)) = line.split_once('\t') else { continue };
            let words: Vec<&str> = head.split(' ').collect();
            match (words[0], &block) {
                ("dir", _) if words.len() == 2 => {
                    let folder = lexical(&work.join(name));
                    listed.folders.push(folder.clone());
                    block = Some(folder);
                }
                ("dir" | "file", Some(folder)) => listed.names.push(folder.join(name)),
                ("exists", None) => listed.paths.push(lexical(&work.join(name))),
                ("file", None) => {
                    let path = lexical(&work.join(name));
                    if words.get(1) == Some(&"absent") {
                        listed.absent.push(path.clone());
                    }
                    listed.paths.push(path);
                }
                _ => {}
            }
        }
        listed
    }
}

/// Whether the manifest answers for `call`'s probe of `path`: a folder,
/// name or path it lists, a name in a listed folder (a new one changes
/// the folder's names, which the manifest checks), or a path in one it
/// records as absent. A listing (`getdents64`) is answered for only where
/// the manifest lists that folder by itself, or for the lone file's own
/// folder (`lone_extras`): a name's line holds a folder's identity, not
/// its names. And two more: the work folder itself, opened or stated but
/// never listed, as its real path is in the manifest's name
/// (`manifestName`); and `work/.git`, which the timings log looks for in
/// the working folder and each one up (timings_log.lsc, `timingsRepo`),
/// and the load too (modules.lsc, `placeRootsOf`), which the manifest
/// lists by an `exists` line (run_manifest.lsc, `gitLines`).
fn covered(path: &Path, call: &str, listed: &Listed, work: &Path) -> bool {
    if call == "getdents64" {
        return listed.folders.iter().chain(&listed.extra_listings).any(|f| f == path);
    }
    if listed.extras.iter().any(|p| p == path) {
        return true;
    }
    path == work
        || path == work.join(".git")
        || listed.folders.iter().chain(&listed.names).chain(&listed.paths).any(|p| p == path)
        || path.parent().is_some_and(|parent| listed.folders.iter().any(|f| f == parent))
        || listed.absent.iter().any(|a| path.starts_with(a))
}

/// What the snapshot looks at in the folder of a lone file that imports
/// nothing and names no dependency, and leaves out of its manifest
/// (`manifestSnapshot`): the folder and its listing, each name in it now,
/// and its packages' package.lsc and `lsc`: the listing of that folder
/// alone (`manifestWalk` lists no folder in it). Nothing else, so a new
/// probe of another name there, or a listing of a folder in it, still
/// fails. With a broken package.lsc, an `lsc` folder or another file in
/// the folder, `LSC_RUN_CACHE=verify` hits as the manifest does
/// (a PR build host, lsc eda05d87, Nov 23 2026). deps.lsc is in the manifest as
/// a single and its text in the key, so a broken or dangling one fails a
/// warm run as a fresh build.
fn lone_extras(listed: &mut Listed, folder: &Path) {
    listed.extra_listings.push(folder.to_path_buf());
    listed.extras.push(folder.to_path_buf());
    for entry in std::fs::read_dir(folder).unwrap() {
        listed.extras.push(entry.unwrap().path());
    }
    for name in ["package.lsc", "lsc"] {
        listed.extras.push(folder.join(name));
    }
}

/// The probes in `trace` (strace `-f -y` lines) of paths in `work`, each
/// with its call, which the manifest does not answer for (`covered`),
/// relative to `work`, once each.
fn uncovered(trace: &str, listed: &Listed, work: &Path) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (path, call) in probes(trace, work) {
        if !covered(&path, &call, listed, work) {
            let relative = path.strip_prefix(work).unwrap();
            let relative = if relative.as_os_str().is_empty() { Path::new(".") } else { relative };
            let shown = format!("{} ({call})", relative.display());
            if !out.contains(&shown) {
                out.push(shown);
            }
        }
    }
    out
}

/// Each path in `work` that a line of `trace` names, with its call: a
/// file call's path, joined to the folder of its descriptor or the
/// working directory that `-y` prints (`AT_FDCWD</w>`, `5</w/app>`); a
/// path alone (`readlink("app/x", ...)`), joined to `work` where it is
/// relative, as `work` is the run's folder; or a listed folder
/// (`getdents64(6</w/app>, ...)`). A line that resumes a call names
/// nothing; its start did.
fn probes(trace: &str, work: &Path) -> Vec<(PathBuf, String)> {
    let mut out = vec![];
    for line in trace.lines() {
        // `<pid> <call>(<arguments>`
        let Some(rest) = line.split_once(' ').map(|(_, r)| r.trim_start()) else { continue };
        let Some((call, args)) = rest.split_once('(') else { continue };
        if call.is_empty() || !call.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        // `symlink`'s and `symlinkat`'s first argument is the link's text,
        // which names no path the call looks at (an entry's seal holds a
        // digest: compiler/lsc/cache.lsc, `cacheSealOf`); the path the call
        // names is the link it makes, after it.
        let args = if call == "symlink" || call == "symlinkat" {
            match args.strip_prefix('"').and_then(|q| q.split_once("\", ")) {
                Some((_, link)) => link,
                None => continue,
            }
        } else {
            args
        };
        let path = if let Some(quoted) = args.strip_prefix('"') {
            quoted.split_once('"').map(|(p, _)| work.join(p))
        } else if let Some((fd, after)) = args.split_once('<') {
            let base = after.split_once('>').map(|(b, _)| PathBuf::from(b));
            let named = after.split_once(">, \"").and_then(|(_, q)| q.split_once('"')).map(|(p, _)| p);
            match (fd.trim().chars().all(|c| c.is_ascii_digit()) || fd == "AT_FDCWD", base, named) {
                (true, Some(base), Some(named)) => Some(base.join(named)),
                (true, Some(base), None) if call == "getdents64" => Some(base),
                _ => None,
            }
        } else {
            None
        };
        if let Some(path) = path.map(|p| lexical(&p))
            && path.starts_with(work)
        {
            out.push((path, call.to_string()));
        }
    }
    out
}

/// `path` with its `.` and `..` folded away by name, as the trace's
/// paths name no link in the work folder (the fixtures make none).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// A file that imports nothing is still built with its folder's
/// deps.lsc read (build.lsc, `folderDeps`), so a hit reads it too. A list
/// the build refuses, broken or naming a folder that is not there, fails
/// a warm run as it fails one with no cache, never taking the entry of
/// before; an edit to a list it takes is a miss; and the folder of a
/// dependency it lists, taken away, fails the run as the build does.
#[test]
fn a_lone_files_deps_list_is_read_on_a_hit_as_its_build_reads_it() {
    let case = Case::new("lone-deps");
    case.write("app/main.lsc", &printing("one"));
    case.age();
    let words = ["app/main.lsc"];
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    // The warm run fails as the run with no cache does: the same status
    // and the same error line.
    let fails_as_fresh = |words: &[&str], said: &str| {
        let warm = case.run_in(own_lsc(), &case.work, words, &[]);
        let cold = case.run_in(own_lsc(), &case.work, words, &[("LSC_RUN_CACHE", "off")]);
        let (warm_said, cold_said) = (text(&warm.stderr), text(&cold.stderr));
        let line = |all: &str| all.lines().find(|l| l.contains(said)).map(str::to_string);
        assert!(!cold.status.success() && line(&cold_said).is_some(), "with no cache:\n{cold_said}");
        assert_eq!(
            (warm.status.code(), line(&warm_said)),
            (cold.status.code(), line(&cold_said)),
            "warm:\n{warm_said}\nwith no cache:\n{cold_said}"
        );
        assert_eq!(text(&warm.stdout), "", "warm ran the program:\n{warm_said}");
    };
    case.write("app/deps.lsc", "[ nope\n");
    fails_as_fresh(&words, "expected an expression");
    case.write("app/deps.lsc", "[\n  Dep(name: \"h\", path: \"../nowhere\")\n]\n");
    fails_as_fresh(&words, "which is not a directory");
    // A list the build takes: an edit is a miss, then a hit.
    case.write("app/deps.lsc", "[]\n");
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    case.write("h/h.lsc", "pub fn x() -> int:\n  0\n");
    case.write("app/deps.lsc", "[\n  Dep(name: \"h\", path: \"../h\")\n]\n");
    case.expect(&words, "one\n", "cache miss");
    case.expect(&words, "one\n", "manifest hit");
    // The dependency's folder taken away.
    std::fs::remove_dir_all(case.path("h")).unwrap();
    aged(&case.work);
    fails_as_fresh(&words, "which is not a directory");
    // A `--dep` names a dependency of a file that imports nothing, with no
    // deps.lsc: the build reads its packages too (build.lsc,
    // `commandPackages`), so the run is linked, misses once and then hits,
    // and the flag's folder taken away fails it as a fresh build.
    std::fs::remove_file(case.path("app/deps.lsc")).unwrap();
    aged(&case.path("app"));
    case.write("g/g.lsc", "pub fn x() -> int:\n  0\n");
    let flagged = ["--dep", "g=g", "app/main.lsc"];
    case.expect(&flagged, "one\n", "cache miss");
    case.expect(&flagged, "one\n", "manifest hit");
    std::fs::remove_dir_all(case.path("g")).unwrap();
    aged(&case.work);
    fails_as_fresh(&flagged, "error");
}
