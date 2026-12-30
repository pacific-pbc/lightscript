//! The flag-catch check (compiler/lsc/flag_catch.lsc): a `catch` after one of lsc/flags' own
//! getters is an error of `lsc check` and `lsc build` unless
//! `LSC_FLAG_CATCH=off`, counted per file in `lsc-baselines.txt` as
//! hand-json is. Its sites come from the type-check, so `lsc fix
//! --write-baseline flag-catch` writes from the counts `--site-counts`
//! wrote, or, given none, from its own checks of each folder (as a
//! library) and file. A file no count names keeps its line as it is.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A program with one site, a `catch` after `getBool`, and two that are
/// none: a `catch` after a method of its own named `getInt`, and a
/// getter's error passed up with `!`.
const PROGRAM: &str = "import lsc/flags

error struct Missing:
  name: str

struct Box:
  n: int

  fn getInt(self, name: str) -> int | Missing:
    if name == \"n\": return self.n
    Missing(name: name)

fn main[log, args]() -> null | flags.FlagError:
  read = flags.parse(
    flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")).flag(flags.intFlag(\"limit\", 3, \"at most\"))
    args.list()
  )
  if read is flags.Parsed:
    verbose = read.getBool(\"verbose\") catch false
    limit = read.getInt(\"limit\")!
    own = Box(n: limit).getInt(\"m\") catch 0
    if verbose: log(f'${limit} ${own}')
  null
";

fn tree(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("lsc-flag-catch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(format!("{}-cache", base.display()));
    std::fs::create_dir_all(base.join(".git")).unwrap();
    std::fs::write(base.join("main.lsc"), PROGRAM).unwrap();
    base
}

fn lsc(dir: &Path, on: bool, words: &[&str]) -> (Output, String) {
    lsc_with(dir, on, words, &[])
}

fn lsc_with(dir: &Path, on: bool, words: &[&str], vars: &[(&str, &str)]) -> (Output, String) {
    lsc_switch(dir, Some(on), words, vars)
}

/// `lsc` with `LSC_FLAG_CATCH` unset, its default.
fn lsc_default(dir: &Path, words: &[&str]) -> (Output, String) {
    lsc_switch(dir, None, words, &[])
}

fn lsc_switch(dir: &Path, on: Option<bool>, words: &[&str], vars: &[(&str, &str)]) -> (Output, String) {
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.envs(vars.iter().copied());
    match on {
        Some(on) => {
            cmd.env("LSC_FLAG_CATCH", if on { "on" } else { "off" });
        }
        None => {
            cmd.env_remove("LSC_FLAG_CATCH");
        }
    }
    // A cache home of the tree's own, beside it, with the build and run caches
    // on, so the cached paths are the ones under test.
    let cache = PathBuf::from(format!("{}-cache", dir.display()));
    cmd.current_dir(dir)
        .args(words)
        // These tests are about flag-catch alone: hand-json, on by default,
        // would also read `--baselines` and count its own lines.
        .env("LSC_HAND_JSON", "off")
        .env("XDG_CACHE_HOME", &cache)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_RUN_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE");
    let out = cmd.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out, said)
}

#[test]
fn a_catch_after_a_getter_is_an_error_where_the_switch_is_on() {
    let base = tree("check");
    let (off, said) = lsc(&base, false, &["check", "main.lsc"]);
    assert!(off.status.success(), "off: the check says nothing: {said}");

    let (on, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!on.status.success(), "on, no line: {said}");
    assert!(
        said.contains("main.lsc:19:39: error: flag-catch: main.lsc has 1 sites; lsc-baselines.txt allows 0;"),
        "the site, at its `catch`: {said}"
    );
    assert!(
        said.contains("`getBool(\"verbose\") catch ...` turns a misread of this program's own flags into the fallback; read the command's values with `flags.values` (docs/l8-flags.md), or drop the `catch` where the function returns FlagError"),
        "what to write instead: {said}"
    );
    assert_eq!(said.matches("flag-catch:").count(), 1, "the program's own `getInt` is no site: {said}");

    // A line that allows it passes; one above it is stale.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (allowed, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(allowed.status.success(), "allowed by its line: {said}");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 2\n").unwrap();
    let (stale, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!stale.status.success(), "a line above the sites: {said}");
    assert!(
        said.contains("flag-catch: stale baseline: main.lsc now has 1 sites; run lsc fix --write-baseline flag-catch to lower it"),
        "stale: {said}"
    );

    // `lsc build` holds the same error.
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (built, said) = lsc(&base, true, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(!built.status.success() && said.contains("flag-catch: main.lsc has 1 sites"), "build: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A path that does not resolve is refused by name, for each check, first
/// or later, rather than passed over as if it held no file.
#[test]
fn a_named_path_that_does_not_exist_is_refused() {
    let base = tree("nopath");
    for check in ["flag-catch", "hand-json"] {
        // The first path is read before the walk; a later one in the walk.
        for paths in [["no/such.lsc", "main.lsc"], ["main.lsc", "no/such.lsc"]] {
            let mut words = vec!["fix", "--write-baseline", check, "--initial"];
            words.extend(paths);
            let (out, said) = lsc(&base, true, &words);
            assert!(!out.status.success(), "{check} {paths:?}: {said}");
            assert!(
                said.contains("lsc fix --write-baseline: no/such.lsc: not found"),
                "{check} {paths:?}: {said}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_check_runs_by_default_and_off_turns_it_off() {
    let base = tree("default");
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    // Unset is on (lsc_switches.lsc; baseline_checks.lsc, `flagCatchOn`).
    let (unset, said) = lsc_default(&base, &["check", "main.lsc"]);
    assert!(!unset.status.success(), "unset, no line: {said}");
    assert!(said.contains("flag-catch: main.lsc has 1 sites; lsc-baselines.txt allows 0;"), "unset: {said}");
    // `LSC_FLAG_CATCH=off` is the kill switch.
    let (off, said) = lsc(&base, false, &["check", "main.lsc"]);
    assert!(off.status.success(), "off: {said}");

    // A build with the switch unset keys its baselines (`flagCatchKeyText`):
    // with the line it passes, and once the line is gone it fails, where a
    // kept executable keyed without them would pass again.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (kept, said) = lsc_default(&base, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(kept.status.success(), "unset, allowed by its line: {said}");
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (again, said) = lsc_default(&base, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(
        !again.status.success() && said.contains("flag-catch: main.lsc has 1 sites"),
        "unset, the line gone: the build misses and judges again: {said}"
    );
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(format!("{}-cache", base.display()));
}

/// A tree `base` (a checkout) whose program is `sub/main.lsc`, built from
/// `sub` by its relative name, so the key's names are from there.
fn moved_tree(name: &str) -> PathBuf {
    let base = tree(name);
    std::fs::remove_file(base.join("main.lsc")).unwrap();
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("sub/main.lsc"), PROGRAM).unwrap();
    base
}

/// The same baseline text one folder higher names another file
/// (`main.lsc` from `base`, not `sub/main.lsc`), so the build keys apart and
/// judges again (flag_catch.lsc, `flagCatchKeyText`: the count its line allows): a kept executable
/// from the first build would skip the gate.
#[test]
fn a_baseline_moved_to_another_folder_keys_apart() {
    let base = moved_tree("moved");
    let sub = base.join("sub");
    std::fs::write(sub.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (first, said) = lsc_default(&sub, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(first.status.success(), "its line beside it: {said}");
    std::fs::remove_file(sub.join("lsc-baselines.txt")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (moved, said) = lsc_default(&sub, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(
        !moved.status.success() && said.contains("flag-catch: sub/main.lsc has 1 sites"),
        "the same text one folder up allows another file: {said}"
    );
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(format!("{}-cache", base.display()));
}

/// A `--baselines` file of the same text in another folder judges from
/// there, so it keys apart too.
#[test]
fn a_given_baseline_in_another_folder_keys_apart() {
    let base = moved_tree("given");
    let sub = base.join("sub");
    std::fs::write(sub.join("b.txt"), "flag-catch main.lsc 1\n").unwrap();
    std::fs::write(base.join("b.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (first, said) = lsc_default(&sub, &["build", "--baselines", "b.txt", "-o", "t.bin", "main.lsc"]);
    assert!(first.status.success(), "given beside it: {said}");
    let (higher, said) = lsc_default(&sub, &["build", "--baselines", "../b.txt", "-o", "t.bin", "main.lsc"]);
    assert!(
        !higher.status.success() && said.contains("flag-catch: sub/main.lsc has 1 sites"),
        "given one folder up: {said}"
    );
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(format!("{}-cache", base.display()));
}

#[test]
fn the_baseline_is_written_from_site_counts() {
    let base = tree("write");
    std::fs::write(base.join("other.lsc"), "fn other() -> int:\n  1\n").unwrap();
    // Counted with the switch on (off, it counts nothing, as hand-json).
    let (counted, said) = lsc(&base, true, &["check", "--site-counts", "counts.txt", "main.lsc"]);
    assert!(counted.status.success(), "--site-counts: {said}");
    let counts = std::fs::read_to_string(base.join("counts.txt")).unwrap();
    assert!(counts.contains("flag-catch main.lsc 1\n"), "the count: {counts}");
    let (built, said) = lsc(&base, true, &["build", "-o", "t.bin", "--site-counts", "built.txt", "main.lsc"]);
    assert!(built.status.success(), "build --site-counts: {said}");
    let built_counts = std::fs::read_to_string(base.join("built.txt")).unwrap();
    assert!(built_counts.contains("flag-catch main.lsc 1\n"), "a build's count: {built_counts}");

    // `--initial` from the counts; a line for a file no counts file names
    // stays as it is when the lines are written again.
    let (initial, said) =
        lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--initial", "--counts", "counts.txt"]);
    assert!(initial.status.success(), "--initial --counts: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(lines, "flag-catch main.lsc 1\n", "{said}");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 3\nflag-catch other.lsc 2\n")
        .unwrap();
    let (lowered, said) =
        lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--counts", "counts.txt"]);
    assert!(lowered.status.success(), "write --counts: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(
        lines, "flag-catch main.lsc 1\nflag-catch other.lsc 2\n",
        "lowered, the unmeasured kept: {said}"
    );

    // `--check --counts` judges the counted file and leaves the other alone.
    let (judged, said) =
        lsc(&base, true, &["fix", "--write-baseline", "flag-catch", "--check", "--counts", "counts.txt"]);
    assert!(judged.status.success(), "--check --counts: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A kept executable or kept program holds no flag-catch error, so with the
/// switch on the cache keys hold the switch and the baseline: turning it on,
/// or editing a line, builds and judges again, while an unchanged build is
/// still a hit.
#[test]
fn a_cached_build_or_run_still_judges_the_baseline() {
    let base = tree("cached");
    let build = ["build", "-o", "t.bin", "main.lsc"];
    // Off: builds and keeps it.
    let (off, said) = lsc(&base, false, &build);
    assert!(off.status.success(), "off: {said}");
    // On, with no line: the kept build is not taken.
    let (on, said) = lsc(&base, true, &build);
    assert!(
        !on.status.success() && said.contains("flag-catch: main.lsc has 1 sites"),
        "on after off: {said}"
    );
    // On, allowed: builds; built again unchanged, a hit.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (allowed, said) = lsc(&base, true, &build);
    assert!(allowed.status.success(), "allowed: {said}");
    let (hit, said) = lsc(&base, true, &build);
    assert!(hit.status.success() && said.contains("cache hit"), "unchanged, a hit: {said}");
    // The line edited: stale, though the source did not change.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 2\n").unwrap();
    let (stale, said) = lsc(&base, true, &build);
    assert!(!stale.status.success() && said.contains("stale baseline"), "an edited line: {said}");

    // `lsc run` likewise: a run kept off is not taken on.
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (ran_off, said) = lsc(&base, false, &["run", "main.lsc"]);
    assert!(ran_off.status.success(), "run off: {said}");
    let (ran_on, said) = lsc(&base, true, &["run", "main.lsc"]);
    assert!(!ran_on.status.success() && said.contains("flag-catch: main.lsc has 1 sites"), "run on: {said}");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (ran_ok, said) = lsc(&base, true, &["run", "main.lsc"]);
    assert!(ran_ok.status.success(), "run allowed: {said}");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 2\n").unwrap();
    let (ran_stale, said) = lsc(&base, true, &["run", "main.lsc"]);
    assert!(!ran_stale.status.success() && said.contains("stale baseline"), "run, an edited line: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A build that skips the bodies nothing reaches (`lsc run --dev`, with
/// `--reached-only`) may see fewer sites in an imported module than there
/// are: that file is never stale, and `--site-counts` gives it no count, so
/// a count never comes out low.
#[test]
fn a_build_that_skips_bodies_neither_calls_stale_nor_counts_low() {
    let base = tree("partial");
    std::fs::write(
        base.join("main.lsc"),
        "import lsc/flags
import helper

fn main[log, args]() -> null | flags.FlagError:
  read = flags.parse(flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")), args.list())
  if read is flags.Parsed:
    if read.getBool(\"verbose\")!: log(helper.used())
  null
",
    )
    .unwrap();
    std::fs::create_dir_all(base.join("helper")).unwrap();
    std::fs::write(
        base.join("helper/helper.lsc"),
        "import lsc/flags

pub fn used() -> str:
  \"used\"

pub fn unused(read: flags.Parsed) -> bool:
  read.getBool(\"verbose\") catch false
",
    )
    .unwrap();
    // The whole check sees the unused function's site.
    let (checked, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(
        !checked.status.success()
            && said.contains("helper/helper.lsc:7:27: error: flag-catch: helper/helper.lsc has 1 sites"),
        "check: {said}"
    );
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch helper/helper.lsc 1\n").unwrap();
    let (checked, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(checked.status.success(), "check, allowed: {said}");
    // The cut build: not stale.
    // `LSC_REACHED_CHECK=reached` holds the build to the cut check, so the
    // unused body is skipped.
    let cut = [("LSC_REACHED_CHECK", "reached")];
    let (ran, said) = lsc_with(&base, true, &["run", "--dev", "main.lsc"], &cut);
    assert!(ran.status.success(), "run --dev, allowed: {said}");
    // Its counts: none for the helper (its body was skipped), never 0.
    let (counted, said) =
        lsc_with(&base, true, &["run", "--dev", "--site-counts", "c.txt", "main.lsc"], &cut);
    assert!(counted.status.success(), "run --dev --site-counts: {said}");
    let counts = std::fs::read_to_string(base.join("c.txt")).unwrap();
    assert!(!counts.contains("flag-catch helper/helper.lsc"), "a count for a skipped body: {counts}");
    assert!(counts.contains("flag-catch main.lsc 0"), "the root's own count: {counts}");
    let _ = std::fs::remove_dir_all(&base);
}

/// What the write refuses: `--sites` for flag-catch (its sites come from
/// the type-check), and `--counts` without `--check` for hand-json (read
/// from text), as before.
#[test]
fn the_write_refuses_sites_for_flag_catch_and_counts_for_hand_json() {
    let base = tree("refusals");
    std::fs::write(base.join("c.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (sites, said) =
        lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--sites", "--counts", "c.txt"]);
    assert!(!sites.status.success() && said.contains("come from the type-check"), "--sites: {said}");
    // And with no `--counts`: refused, and nothing written.
    let before = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap_or_default();
    let (bare_sites, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--sites"]);
    assert!(
        !bare_sites.status.success() && said.contains("come from the type-check"),
        "--sites with no --counts: {said}"
    );
    assert_eq!(std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap_or_default(), before);
    let (hand, said) = lsc(&base, false, &["fix", "--write-baseline", "hand-json", "--counts", "c.txt"]);
    assert!(
        !hand.status.success() && said.contains("--counts goes with `--check`"),
        "hand-json --counts: {said}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// `--site-counts` counts from the type-check, which a kept executable or
/// kept program skips: a build or run given it after an unchanged one
/// (whose keys are the same) still writes the count.
#[test]
fn site_counts_after_a_kept_build_or_run_still_count() {
    let base = tree("kept-counts");
    // On, allowed, so the plain build and run pass and are kept under the
    // same key the counting ones look up.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (built, said) = lsc(&base, true, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(built.status.success(), "build: {said}");
    let (counted, said) = lsc(&base, true, &["build", "-o", "t.bin", "--site-counts", "b.txt", "main.lsc"]);
    assert!(counted.status.success(), "build --site-counts: {said}");
    let counts = std::fs::read_to_string(base.join("b.txt")).unwrap();
    assert!(counts.contains("flag-catch main.lsc 1\n"), "a build's count after a kept one: {counts}");
    let (ran, said) = lsc(&base, true, &["run", "main.lsc"]);
    assert!(ran.status.success(), "run: {said}");
    let (ran_counted, said) = lsc(&base, true, &["run", "--site-counts", "r.txt", "main.lsc"]);
    assert!(ran_counted.status.success(), "run --site-counts: {said}");
    let counts = std::fs::read_to_string(base.join("r.txt")).unwrap();
    assert!(counts.contains("flag-catch main.lsc 1\n"), "a run's count after a kept one: {counts}");
    let _ = std::fs::remove_dir_all(&base);
}

/// With the switch on, a `--baselines` file that can't be read is refused
/// after a kept build as on a cold one.
#[test]
fn an_unreadable_baselines_file_is_refused_after_a_kept_build() {
    let base = tree("unreadable");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (built, said) = lsc(&base, true, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(built.status.success(), "build: {said}");
    let (typo, said) = lsc(&base, true, &["build", "-o", "t.bin", "--baselines", "typo.txt", "main.lsc"]);
    assert!(!typo.status.success() && said.contains("cannot be read"), "a typo after a kept build: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Off, `--site-counts` writes no flag-catch line and no `--baselines` file
/// is read, as hand-json's.
#[test]
fn off_counts_nothing_and_reads_no_baselines() {
    let base = tree("off");
    let (off, said) =
        lsc(&base, false, &["check", "--baselines", "nowhere.txt", "--site-counts", "o.txt", "main.lsc"]);
    assert!(off.status.success(), "off: {said}");
    assert_eq!(std::fs::read_to_string(base.join("o.txt")).unwrap(), "", "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Off, `--site-counts` counts no flag-catch site, so it keeps the kept
/// executable and kept program as on main.
#[test]
fn off_site_counts_keep_the_kept_build_and_run() {
    let base = tree("off-kept");
    let (built, said) = lsc(&base, false, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(built.status.success(), "build: {said}");
    let (again, said) = lsc(&base, false, &["build", "-o", "t.bin", "--site-counts", "b.txt", "main.lsc"]);
    assert!(again.status.success() && said.contains("cache hit"), "off build --site-counts, a hit: {said}");
    let (ran, said) = lsc(&base, false, &["run", "main.lsc"]);
    assert!(ran.status.success(), "run: {said}");
    let (ran_again, said) = lsc(&base, false, &["run", "--site-counts", "r.txt", "main.lsc"]);
    assert!(ran_again.status.success() && said.contains("cache hit"), "off run --site-counts, a hit: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// With no `--counts`, `lsc fix --write-baseline flag-catch` counts the
/// sites itself: each folder checked as a library, and a folder of separate
/// programs (no one module) file by file. A file no check can count keeps
/// its line and is named on standard error.
#[test]
fn the_write_counts_the_sites_itself() {
    let base = tree("selfrun");
    let script = |name: &str| {
        format!(
            "import lsc/flags

fn main[log, args]() -> null:
  read = flags.parse(flags.command(\"{name}\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")), args.list())
  if read is flags.Parsed:
    if read.getBool(\"verbose\") catch false: log(\"v\")
  null
"
        )
    };
    std::fs::create_dir_all(base.join("scripts")).unwrap();
    std::fs::write(base.join("scripts/a.lsc"), script("a")).unwrap();
    std::fs::write(base.join("scripts/b.lsc"), script("b")).unwrap();
    // A folder of two module files, counted whole as a library; a site in
    // the one that is no root's.
    std::fs::create_dir_all(base.join("lib/reads")).unwrap();
    std::fs::write(
        base.join("lib/reads/quiet.lsc"),
        // It calls `other`, from the folder's other file, so it checks only
        // with its folder: the folder round alone can count it.
        "import lsc/flags\n\npub fn quiet(read: flags.Parsed) -> bool:\n  (read.getBool(\"verbose\") catch false) and other() == 1\n",
    )
    .unwrap();
    std::fs::write(base.join("lib/reads/other.lsc"), "pub fn other() -> int:\n  1\n").unwrap();
    // A folder that is no one module (two `main`s): each program alone, and
    // the file with no `main` as a library.
    std::fs::create_dir_all(base.join("mixed")).unwrap();
    std::fs::write(base.join("mixed/p.lsc"), script("p")).unwrap();
    std::fs::write(base.join("mixed/r.lsc"), "fn main() -> null:\n  null\n").unwrap();
    std::fs::write(
        base.join("mixed/q.lsc"),
        "import lsc/flags\n\npub fn q(read: flags.Parsed) -> bool:\n  read.getBool(\"verbose\") catch false\n",
    )
    .unwrap();
    std::fs::create_dir_all(base.join("broken")).unwrap();
    // The self-count checks it, as every file, and it fails.
    std::fs::write(base.join("broken/broken.lsc"), "fn main(\n  read.getBool(\n").unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch broken/broken.lsc 2\n").unwrap();
    let (wrote, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch"]);
    // A first write only lowers or keeps: broken's line stays, unmeasured;
    // the files with sites and no line are named, as the check names them,
    // and fail the write.
    assert!(
        !wrote.status.success() && said.contains("flag-catch scripts/a.lsc: has 1 sites"),
        "write: {said}"
    );
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(lines, "flag-catch broken/broken.lsc 2\n", "{said}");
    assert!(said.contains("broken/broken.lsc not measured, its line kept"), "named: {said}");
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (initial, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--initial"]);
    assert!(initial.status.success(), "--initial: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(
        lines,
        "flag-catch lib/reads/quiet.lsc 1\nflag-catch main.lsc 1\nflag-catch mixed/p.lsc 1\nflag-catch mixed/q.lsc 1\nflag-catch scripts/a.lsc 1\nflag-catch scripts/b.lsc 1\n",
        "{said}"
    );
    // The lines it wrote hold: the check passes with the switch on.
    let (checked, said) = lsc(&base, true, &["check", "scripts/a.lsc"]);
    assert!(checked.status.success(), "check with the lines: {said}");
    // `--check` counts again and agrees, by itself and on a named path with
    // `--baselines`; a path outside that folder is refused.
    let (agrees, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(!agrees.status.success() && said.contains("1 files not measured"), "broken is named: {said}");
    // With a file unmeasured, the measured lines are still compared: a stale
    // one is said beside it.
    std::fs::write(
        base.join("lsc-baselines.txt"),
        lines.replace("flag-catch main.lsc 1", "flag-catch main.lsc 2"),
    )
    .unwrap();
    let (both, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(
        !both.status.success() && said.contains("stale") && said.contains("not measured"),
        "stale and unmeasured together: {said}"
    );
    std::fs::write(base.join("lsc-baselines.txt"), &lines).unwrap();
    // A path outside the root, with no `--baselines`, is named and fails
    // `--check`.
    let out_dir = PathBuf::from(format!("{}-out", base.display()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(out_dir.join(".git")).unwrap();
    std::fs::write(out_dir.join("o.lsc"), script("o")).unwrap();
    let out_arg = format!("../{}", out_dir.file_name().unwrap().to_str().unwrap());
    let (named_out, said) =
        lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check", ".", &out_arg]);
    assert!(
        !named_out.status.success() && said.contains("not measured: it is outside"),
        "outside, named: {said}"
    );
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::remove_dir_all(base.join("broken")).unwrap();
    let (agrees, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(agrees.status.success() && !said.contains("not measured"), "--check agrees: {said}");
    let (named, said) = lsc(
        &base,
        false,
        &["fix", "--write-baseline", "flag-catch", "--check", "--baselines", "lsc-baselines.txt", "scripts"],
    );
    assert!(named.status.success(), "a named path: {said}");
    let (outside, said) = lsc(
        &base,
        false,
        &["fix", "--write-baseline", "flag-catch", "--check", "--baselines", "lsc-baselines.txt", ".."],
    );
    assert!(!outside.status.success() && said.contains("is outside the folder"), "outside: {said}");
    // A site with no line is over under `--check`, and the message offers no
    // allow comment, which flag-catch takes none of.
    std::fs::write(base.join("lsc-baselines.txt"), lines.replace("flag-catch main.lsc 1\n", "")).unwrap();
    let (over, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(
        !over.status.success()
            && said.contains("main.lsc: has 1 sites")
            && !said.contains("// allow:")
            && !said.contains("--sites")
            && said.contains("LSC_FLAG_CATCH=on lsc check"),
        "an uncounted site: {said}"
    );
    // For a module's file, the hint names a check that reads it: its folder
    // as a library.
    std::fs::write(base.join("lsc-baselines.txt"), lines.replace("flag-catch lib/reads/quiet.lsc 1\n", ""))
        .unwrap();
    let (over_mod, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(
        !over_mod.status.success() && said.contains("--lib ") && said.contains("lib/reads/`"),
        "a module file's hint: {said}"
    );
    // A line above the count is stale under `--check`.
    std::fs::write(
        base.join("lsc-baselines.txt"),
        lines.replace("flag-catch main.lsc 1", "flag-catch main.lsc 2"),
    )
    .unwrap();
    let (stale, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--check"]);
    assert!(!stale.status.success() && said.contains("stale"), "a stale line: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A plain write agrees with the check: a file whose sites are over its line
/// (no line is 0) is named with the check's message and the write fails,
/// where it said only "unchanged" and passed while `lsc check` failed (a
/// consumer's file with 5 sites and no line, after a compiler bump). The
/// write still never raises or adds a line. So do the two early ends of the
/// write (every line dropped, so the file is removed; the file left as it
/// was) and a write from `--counts`.
#[test]
fn a_plain_write_names_a_file_over_its_line_and_fails() {
    let base = tree("over");
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch gone.lsc 1\n").unwrap();
    let (checked, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(
        !checked.status.success()
            && said.contains("flag-catch: main.lsc has 1 sites; lsc-baselines.txt allows 0;"),
        "the check: {said}"
    );
    let (wrote, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch"]);
    assert!(!wrote.status.success(), "the write fails: {said}");
    assert!(
        said.contains("flag-catch main.lsc: has 1 sites; lsc-baselines.txt allows 0")
            && said.contains("LSC_FLAG_CATCH=on lsc check"),
        "the write names the file the check names: {said}"
    );
    // The line for a file that is gone is still dropped, and none is added.
    assert!(
        !base.join("lsc-baselines.txt").exists(),
        "no line raised or added: {:?}",
        std::fs::read_to_string(base.join("lsc-baselines.txt"))
    );
    // The file unchanged (another check's line only): the write still
    // names main.lsc and fails, and the file is as it was.
    std::fs::write(base.join("lsc-baselines.txt"), "other-check x.lsc 5\n").unwrap();
    let (unchanged, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch"]);
    assert!(
        !unchanged.status.success()
            && said.contains("lsc-baselines.txt unchanged")
            && said.contains("flag-catch main.lsc: has 1 sites; lsc-baselines.txt allows 0"),
        "unchanged, and over: {said}"
    );
    assert_eq!(std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap(), "other-check x.lsc 5\n");
    // From counts made already (`--counts`, as under Bazel): a counted file
    // with sites and no line is named the same way, and the write fails.
    let (counted, said) = lsc(&base, true, &["check", "--site-counts", "counts.txt", "main.lsc"]);
    assert!(
        std::fs::read_to_string(base.join("counts.txt"))
            .unwrap_or_default()
            .contains("flag-catch main.lsc 1\n"),
        "the count ({:?}): {said}",
        counted.status
    );
    let (from_counts, said) =
        lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--counts", "counts.txt"]);
    assert!(
        !from_counts.status.success()
            && said.contains("flag-catch main.lsc: has 1 sites; lsc-baselines.txt allows 0"),
        "--counts, over: {said}"
    );
    assert_eq!(std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap(), "other-check x.lsc 5\n");
    // With its line, the write passes and keeps it.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 1\n").unwrap();
    let (agrees, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch"]);
    assert!(agrees.status.success() && said.contains("unchanged"), "with its line: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A module folder that resolves an import only beside its program's root
/// (as the post office's do) can't be checked alone: the self-count
/// checks the programs of the nearest folder above it, which read it.
#[test]
fn a_module_read_only_from_its_program_is_counted_through_it() {
    let base = tree("above");
    std::fs::create_dir_all(base.join("app/a")).unwrap();
    std::fs::create_dir_all(base.join("app/b")).unwrap();
    std::fs::write(
        base.join("app/main.lsc"),
        "import lsc/flags\nimport a\n\nfn main[log, args]() -> null:\n  read = flags.parse(flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")), args.list())\n  if read is flags.Parsed:\n    if a.quiet(read): log(\"q\")\n  null\n",
    )
    .unwrap();
    std::fs::write(
        base.join("app/a/a.lsc"),
        "import lsc/flags\nimport b\n\npub fn quiet(read: flags.Parsed) -> bool:\n  (read.getBool(\"verbose\") catch false) and b.yes()\n",
    )
    .unwrap();
    std::fs::write(base.join("app/b/b.lsc"), "pub fn yes() -> bool:\n  true\n").unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (initial, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--initial", "app"]);
    assert!(initial.status.success(), "--initial: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(lines, "flag-catch app/a/a.lsc 1\n", "{said}");
    assert!(!said.contains("not measured"), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Where the flag's name is no string literal, the message says `"name"`.
#[test]
fn the_message_names_a_flag_given_by_a_variable_as_name() {
    let base = tree("varname");
    std::fs::write(
        base.join("main.lsc"),
        "import lsc/flags\n\nfn main[log, args]() -> null:\n  read = flags.parse(flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")), args.list())\n  which = \"verbose\"\n  if read is flags.Parsed:\n    if read.getBool(which) catch false: log(\"v\")\n  null\n",
    )
    .unwrap();
    let (on, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!on.status.success() && said.contains("`getBool(\"name\") catch ...` turns"), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A program for the wider sites: one of each kind
/// that counts, and the shapes that don't. Lines, 1-based:
/// - 7: `catch` on a name bound to `getBool` (counts);
/// - 8: `is FlagError` on that name, which logs (counts);
/// - 9: `is FlagError` on a getter's name that only returns it (no site);
/// - 13: a pipe case `| is flags.FlagError` on `getInt` (counts);
/// - 18: `getString(name) catch ""` in `text`, a helper: the inline site
///   the check always counts;
/// - 24 and 25: two calls of `text` (count, one each);
/// - 29: `flags.values(...) catch Given()` (counts);
/// - 30: `flags.values(...) catch return null`, which handles it (no site);
/// - 38: `self.read.getString(name) catch ""` in `Cmd.text`, a method
///   helper: an inline site; 45: a call of it, `c.text("a")` (counts);
/// - 48: `catch` on a `let` name, which may be bound again (no site);
/// - 50: a negated test, `is not FlagError` (no site);
/// - 51: `flags.values(...) catch fallback()`, a fallback other than
///   constructing the values' type (no site).
const WIDE: &str = "import lsc/flags
import lsc/json

fn read1[log](read: flags.Parsed) -> null | flags.FlagError:
  r = read.getBool(\"verbose\")
  n = read.getInt(\"limit\")
  quiet = r catch false
  if r is flags.FlagError: log(\"bad\")
  if n is flags.FlagError:
    return n
  if read.getInt(\"limit\"):
    | is int: log(\"n\")
    | is flags.FlagError: log(\"x\")
  if quiet: log(\"q\")
  null

fn text(read: flags.Parsed, name: str) -> str:
  read.getString(name) catch \"\"

struct Given:
  verbose: bool = false

fn read2[log](read: flags.Parsed) -> null:
  log(text(read, \"a\"))
  log(text(read, \"b\"))
  null

fn read3[log](read: flags.Parsed) -> null:
  g = flags.values(read, json.codec<Given>()) catch Given()
  h = flags.values(read, json.codec<Given>()) catch return null
  if g.verbose and h.verbose: log(\"v\")
  null

struct Cmd:
  read: flags.Parsed

  fn text(self, name: str) -> str:
    self.read.getString(name) catch \"\"

fn fallback() -> Given:
  Given(verbose: true)

fn read4[log](read: flags.Parsed) -> null:
  c = Cmd(read: read)
  log(c.text(\"a\"))
  let r = read.getBool(\"verbose\")
  now r = read.getBool(\"verbose\")
  q = r catch false
  s = read.getBool(\"verbose\")
  if s is not flags.FlagError: log(\"ok\")
  g = flags.values(read, json.codec<Given>()) catch fallback()
  if q and g.verbose: log(\"v\")
  null

fn main[log, args]() -> null | flags.FlagError:
  read = flags.parse(
    flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")).flag(flags.intFlag(\"limit\", 3, \"at most\")).flag(flags.stringFlag(\"a\", \"\", \"a\")).flag(flags.stringFlag(\"b\", \"\", \"b\"))
    args.list()
  )
  if read is flags.Parsed:
    read1(read)!
    read2(read)
    read3(read)
    read4(read)
  null
";

#[test]
fn the_wider_sites_count() {
    let base = tree("wide");
    std::fs::write(base.join("main.lsc"), WIDE).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    // The two inline sites and seven more.
    let (on, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!on.status.success(), "on: {said}");
    assert!(
        said.contains("flag-catch: main.lsc has 9 sites; lsc-baselines.txt allows 0;"),
        "on, 9 sites: {said}"
    );
    for line in [7, 8, 13, 18, 24, 25, 29, 38, 45] {
        let at = format!("main.lsc:{line}:");
        let found = said.lines().any(|l| l.starts_with(&at) && l.contains(": error: flag-catch"));
        assert!(found, "a site on line {line}: {said}");
    }
    // Each kind says what it is.
    for (line, what) in [
        (7, "`getBool(\"verbose\")`'s FlagError, handled here, hides a misread"),
        (13, "`getInt(\"limit\")`'s FlagError, handled here,"),
        (24, "`text` swallows a getter's FlagError for the flag it is given"),
        (
            29,
            "`flags.values(...) catch` with the values' own defaults ignores the user's invalid input in silence",
        ),
    ] {
        let at = format!("main.lsc:{line}:");
        let found = said.lines().any(|l| l.starts_with(&at) && l.contains(what));
        assert!(found, "line {line} says {what}: {said}");
    }
    for line in [9, 30, 48, 50, 51] {
        assert!(!said.contains(&format!("main.lsc:{line}:")), "no site on line {line}: {said}");
    }
    // A line for the 9 passes.
    std::fs::write(base.join("lsc-baselines.txt"), "flag-catch main.lsc 9\n").unwrap();
    let (allowed, said) = lsc(&base, true, &["build", "-o", "t.bin", "main.lsc"]);
    assert!(allowed.status.success(), "allowed: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// `lsc fix --write-baseline flag-catch` counts a helper's calls from a file
/// that names no getter. The helper is in a module of its own (`cli`), and
/// `main.lsc` only calls it, so a prefilter that skipped a file calling no
/// getter by name would count main.lsc 0 unchecked.
#[test]
fn the_wider_write_counts_a_helpers_calls_from_a_file_that_names_no_getter() {
    let base = tree("wide-write");
    std::fs::create_dir_all(base.join("cli")).unwrap();
    std::fs::write(
        base.join("cli/cli.lsc"),
        "import lsc/flags\n\npub fn text(read: flags.Parsed, name: str) -> str:\n  read.getString(name) catch \"\"\n",
    )
    .unwrap();
    std::fs::write(
        base.join("main.lsc"),
        "import lsc/flags
import cli

fn main[log, args]() -> null:
  read = flags.parse(flags.command(\"t\", \"T.\").flag(flags.stringFlag(\"a\", \"\", \"a\")), args.list())
  if read is flags.Parsed:
    log(cli.text(read, \"a\"))
    log(cli.text(read, \"a\"))
  null
",
    )
    .unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (on, said) = lsc(&base, false, &["fix", "--write-baseline", "flag-catch", "--initial"]);
    assert!(on.status.success(), "on: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert_eq!(
        lines, "flag-catch cli/cli.lsc 1\nflag-catch main.lsc 2\n",
        "on, the helper's two calls in main.lsc too: {said}"
    );
    // The check agrees with the lines it wrote.
    let (checked, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(checked.status.success(), "on, the written lines pass: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The review's follow-up shapes, with the wider sites on (lines, 1-based):
/// - 4: `getString(name) catch ""` in `flagText`, a helper: the inline site
///   the check always counts; 7: `flagBool` passes its own `name` on to
///   it, so `flagBool` is a helper too and that call counts;
/// - 11: `is bool` with an else, which the FlagError takes (counts);
/// - 15: `is bool` whose else is only an `elif` on the same name (no site:
///   the `elif`'s own test, 17, `is FlagError`, counts);
/// - 21: a pipe case `| else` beside `| is int` (counts);
/// - 22: `is not FlagError` with an else (counts);
/// - 31: `catch` on a name bound to a getter inside a block (counts);
/// - 34: `catch` on a later `r` bound to `int.parse`, not the block's
///   getter-bound `r` (no site);
/// - 44: two calls of `flagBool` (count, one each);
/// - 52: `catch` on a getter-bound `r` in one branch (counts); 56: `catch` on
///   a loop's own `r` in the other branch (no site: it is no getter's).
const WIDE_SHAPES: &str = "import lsc/flags

fn flagText(read: flags.Parsed, name: str) -> str:
  read.getString(name) catch \"\"

fn flagBool(read: flags.Parsed, name: str) -> bool:
  flagText(read, name) == \"yes\"

fn branches[log](read: flags.Parsed) -> null:
  r = read.getBool(\"verbose\")
  if r is bool:
    log(\"b\")
  else:
    log(\"e\")
  if r is bool:
    log(\"b\")
  elif r is flags.FlagError:
    log(\"e\")
  if read.getInt(\"limit\"):
    | is int: log(\"i\")
    | else: log(\"x\")
  if r is not flags.FlagError:
    log(\"ok\")
  else:
    log(\"bad\")
  null

fn scoped[log](read: flags.Parsed) -> null:
  if true:
    r = read.getBool(\"verbose\")
    v = r catch false
    if v: log(\"v\")
  r = int.parse(\"3\")
  x = r catch 0
  log(f'${x}')
  null

fn main[log, args]() -> null:
  read = flags.parse(
    flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")).flag(flags.intFlag(\"limit\", 3, \"at most\")).flag(flags.stringFlag(\"a\", \"\", \"a\")).flag(flags.stringFlag(\"b\", \"\", \"b\"))
    args.list()
  )
  if read is flags.Parsed:
    if flagBool(read, \"a\") and flagBool(read, \"b\"): log(\"ab\")
    branches(read)
    scoped(read)
  null

fn sibling[log](read: flags.Parsed, wide: bool) -> null:
  if wide:
    r = read.getBool(\"verbose\")
    v = r catch false
    log(f'${v}')
  else:
    for r in [int.parse(\"1\")]:
      x = r catch 0
      log(f'${x}')
  null
";

#[test]
fn the_wider_sites_take_else_branches_blocks_and_wrappers_of_helpers() {
    let base = tree("wide-shapes");
    std::fs::write(base.join("main.lsc"), WIDE_SHAPES).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (on, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!on.status.success(), "on: {said}");
    assert!(
        said.contains("flag-catch: main.lsc has 10 sites; lsc-baselines.txt allows 0;"),
        "on, 10 sites: {said}"
    );
    let on_line = |line: u32| {
        let at = format!("main.lsc:{line}:");
        said.lines().filter(|l| l.starts_with(&at) && l.contains(": error: flag-catch")).count()
    };
    for line in [4, 7, 11, 17, 21, 22, 31, 52] {
        assert_eq!(on_line(line), 1, "one site on line {line}: {said}");
    }
    assert_eq!(on_line(44), 2, "the two calls of flagBool: {said}");
    for line in [15, 34, 56] {
        assert_eq!(on_line(line), 0, "no site on line {line}: {said}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The wrapper and branch shapes the second review asked for, in a tree with
/// a helper module (`cli`). Lines of main.lsc, 1-based:
/// - 8: `Opts.text`, a method helper: its inline site; 11: the method
///   wrapper `Opts.on` calls it as `self.text(name)` (counts: the receiver
///   stands for `self`, parameter 0);
/// - 14: `modWrap` calls the module helper as `cli.text(read, name)`
///   (counts: the module is the call's first kid);
/// - 18: `is bool` with no else, and 19: `is not FlagError` with no else
///   (no site: no branch the FlagError takes);
/// - 20: `is not bool`, whose then branch the FlagError takes (counts);
/// - 23: `| is FlagError` beside `| else` (counts once, on the FlagError
///   case; none on 24);
/// - 26: an `opt*` getter's `is null` with an else, and 31-32: its pipe
///   `| is int` and `| else` (no site: those branches get a value too);
/// - 42: `o.on("a")` and `modWrap(read, "b")`, a call of each wrapper;
/// - 76-106: the follow-up shapes (the assertions' comment says each).
const WIDE_WRAPPERS_MAIN: &str = "import lsc/flags
import cli

struct Opts:
  read: flags.Parsed

  fn text(self, name: str) -> str:
    self.read.getString(name) catch \"\"

  fn on(self, name: str) -> bool:
    self.text(name) == \"yes\"

fn modWrap(read: flags.Parsed, name: str) -> bool:
  cli.text(read, name) == \"yes\"

fn tests[log](read: flags.Parsed) -> null:
  r = read.getBool(\"verbose\")
  if r is bool: log(\"b\")
  if r is not flags.FlagError: log(\"ok\")
  if r is not bool:
    log(\"bad\")
  if read.getInt(\"limit\"):
    | is flags.FlagError: log(\"e\")
    | else: log(\"x\")
  o = read.optString(\"a\")
  if o is null:
    log(\"none\")
  else:
    log(\"some\")
  if read.optInt(\"n\"):
    | is int: log(\"n\")
    | else: log(\"x\")
  null

fn main[log, args]() -> null:
  read = flags.parse(
    flags.command(\"t\", \"T.\").flag(flags.boolFlag(\"verbose\", false, \"say more\")).flag(flags.intFlag(\"limit\", 3, \"at most\")).flag(flags.stringFlag(\"a\", \"\", \"a\")).flag(flags.intFlag(\"n\", 0, \"n\"))
    args.list()
  )
  if read is flags.Parsed:
    o = Opts(read: read)
    if o.on(\"a\") and modWrap(read, \"b\"): log(\"ab\")
    tests(read)
  null

fn freeText(read: flags.Parsed, name: str) -> str:
  r = read.getString(name)
  r catch \"\"

fn ufcsWrap(read: flags.Parsed, name: str) -> bool:
  read.freeText(name) == \"yes\"

fn useUfcs(read: flags.Parsed) -> bool:
  ufcsWrap(read, \"c\")

fn notArm[log](read: flags.Parsed) -> null:
  if read.getInt(\"limit\"):
    | is not int: log(\"e\")
    | else: log(\"x\")
  null

fn refused(name: str, e: flags.FlagError) -> str:
  \"--\" + name + \": \" + e.message

fn textOf(read: flags.Parsed, name: str) -> str:
  got = read.getString(name)
  if got is flags.FlagError: return refused(name, got)
  got

fn useTextOf(read: flags.Parsed) -> str:
  textOf(read, \"d\")

const tag_prefix: str = \"p\"

fn tagged(prefix: str, read: flags.Parsed, name: str) -> str:
  got = read.getString(name) catch \"\"
  prefix + got

fn viaConst(read: flags.Parsed, name: str) -> str:
  tag_prefix.tagged(read, name)

fn useConst(read: flags.Parsed) -> str:
  viaConst(read, \"e\")

fn optElse[log](read: flags.Parsed) -> null:
  if read.optString(\"a\"):
    | is not flags.FlagError: log(\"v\")
    | else: log(\"e\")
  null

fn two(read: flags.Parsed, a: str, b: str) -> str:
  x = read.getString(a) catch \"\"
  y = read.getString(b) catch \"\"
  x + y

fn viaFirst(read: flags.Parsed, name: str) -> str:
  two(read, name, \"lit\")

fn useFirst(read: flags.Parsed) -> str:
  viaFirst(read, \"f\")

fn notWrap(read: flags.Parsed) -> bool:
  modWrap(read, \"lit\")

fn useNotWrap(read: flags.Parsed) -> bool:
  notWrap(read)

fn optNotT[log](read: flags.Parsed) -> null:
  if read.optString(\"a\"):
    | is not flags.FlagError: log(\"value or none\")
    | is not str: log(\"only the error\")
    | else: log(\"x\")
  null

fn optNotTOnly[log](read: flags.Parsed) -> null:
  if read.optString(\"a\"):
    | is not flags.FlagError: log(\"value or none\")
    | is not str: log(\"only the error\")
  null
";
const WIDE_WRAPPERS_CLI: &str = "import lsc/flags

pub fn text(read: flags.Parsed, name: str) -> str:
  read.getString(name) catch \"\"
";

#[test]
fn the_wider_sites_take_method_and_module_wrappers_and_only_the_errors_branch() {
    let base = tree("wide-wrappers");
    std::fs::write(base.join("main.lsc"), WIDE_WRAPPERS_MAIN).unwrap();
    std::fs::create_dir_all(base.join("cli")).unwrap();
    std::fs::write(base.join("cli/cli.lsc"), WIDE_WRAPPERS_CLI).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let (on, said) = lsc(&base, true, &["check", "main.lsc"]);
    assert!(!on.status.success(), "on: {said}");
    assert!(
        said.contains("flag-catch: main.lsc has 22 sites; lsc-baselines.txt allows 0;"),
        "on, 22 sites: {said}"
    );
    let on_line = |line: u32| {
        let at = format!("main.lsc:{line}:");
        said.lines().filter(|l| l.starts_with(&at) && l.contains(": error: flag-catch")).count()
    };
    // 48: a `catch` on a name bound to a getter; 51: the method-style call
    // of that helper, `read.freeText(name)`, whose receiver is its first
    // argument; 54: a call of that wrapper; 58: `| is not int`, the first
    // case that takes the error, before `| else`.
    for line in [8, 11, 14, 20, 23, 48, 51, 54, 58] {
        assert_eq!(on_line(line), 1, "one site on line {line}: {said}");
    }
    assert_eq!(on_line(42), 2, "a call of each wrapper: {said}");
    // 67 reads the error it reports, so `textOf` is no helper and its call
    // on 71 counts nothing.
    for line in [18, 19, 24, 26, 28, 31, 32, 59, 67, 71] {
        assert_eq!(on_line(line), 0, "no site on line {line}: {said}");
    }
    // 76, 92 and 93: inline sites. 80: `tag_prefix.tagged(read, name)`, a
    // top-level `const` as the receiver, which is no module, so `read`
    // and `name` are the helper's 2nd and 3rd arguments: `viaConst` passes
    // its own `name` as the flag's name, and its call on 83 counts (the
    // checked program holds the receiver as a call of the `const`'s getter,
    // so this guards that the receiver is never taken for a module). 88: an
    // `opt*` getter's `| else` after `| is not FlagError`, which takes only
    // the error. 97: `two` reads both `a` and `b` with a swallow, and
    // `viaFirst` passes its own `name` as the first of them, so its call
    // on 100 counts. 103: `modWrap(read, "lit")` calls a helper. 111: an
    // `opt*` getter's `| is not str` after `| is not FlagError`, which takes
    // only the error; 118: the same with no `| else` after it, where main
    // counted nothing.
    for line in [76, 80, 83, 88, 92, 93, 97, 100, 103, 111, 118] {
        assert_eq!(on_line(line), 1, "one site on line {line}: {said}");
    }
    // 87: `| is not FlagError`, whose case takes the values. 106: `notWrap`
    // passes its own `read` only in `modWrap`'s first place and a literal
    // where `modWrap` takes the flag's name (`cli.text(read, name)` gives
    // `name` as `cli.text`'s 2nd argument), so it is no helper and its call
    // counts nothing. 110: that `| is not FlagError`; 112: the `| else`
    // after `| is not str`, which gets nothing.
    for line in [87, 106, 110, 112, 117] {
        assert_eq!(on_line(line), 0, "no site on line {line}: {said}");
    }
    let _ = std::fs::remove_dir_all(&base);
}
