//! Every lib harness package builds.
//!
//! A harness is a program kept beside its lib for a person to run by hand,
//! such as lib/jobs's benches (lib/jobs/README.md, "Testing") or
//! lib/oslog's run against the host's log. `lsc test` passes over a
//! `harness` folder (compiler/lsc2/tester.lsc), so nothing else builds
//! one: once lib/jobs's five stopped building and no run said so,
//! until they were fixed by hand.
//!
//! 1. `every_lib_harness_builds` finds each harness package, a folder
//!    `lib/<lib>/harness` or `lib/<lib>/harness/<name>` that holds a
//!    package.lsc, and runs `lsc build` on each, all at once. It fails
//!    naming each one that did not build, with what lsc said. It builds no
//!    harness that `BUILT_BY_THEIR_TESTS` leaves to its own test, and
//!    runs none.
//! 2. `each_harness_left_to_its_test_is_one_that_test_builds` keeps that
//!    table true.
//! 3. `a_harness_that_does_not_build_is_named_with_what_lsc_said` runs the
//!    same search and builds on a lib of its own, with one harness that
//!    does not build.
//! 4. `the_build_limit_leaves_room_on_a_loaded_smt_host` keeps the CPU
//!    limit at least `cpu_limit::LOADED_SMT_FACTOR` times the costliest
//!    build's time alone, and each build at `BUILD_WORKERS` CPU workers.
//!
//! Our CI runs this file for any change under lib/ (its affected-first
//! rule 14, `folderReaders`): a harness, the lib it builds against, or a
//! lib that one imports. It names none of our CI's own files, so a change
//! to our CI alone does not run it.

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// CPU time for one harness's build: at least `cpu_limit::LOADED_SMT_FACTOR`
/// times `QUIET_LARGEST_BUILD`
/// (`the_build_limit_leaves_room_on_a_loaded_smt_host`). It still stops a
/// build that spins without end; on a hit, the test fails naming the
/// harness and the CPU it took.
const BUILD_LIMIT: Duration = Duration::from_secs(120);

/// The CPU time the costliest harness build took with no cache, at
/// `BUILD_WORKERS`: lib/sqlite/harness/slt, 10.5 to 11.1 s alone on
/// a 64-CPU host, and 10.4 to 11.1 s on a 256-CPU PR build host with all
/// 13 builds at once into one cache, as this test runs them, on Nov 25
/// 2026 (lsc cdf4566d and 7feea8a1). Next came lib/sqlite/harness/writedb,
/// 10.6 to 10.7 s; the jobs harnesses 5.6 to 6.1 s; the rest 1.6 to 2.6 s.
const QUIET_LARGEST_BUILD: Duration = Duration::from_secs(12);

/// The CPU workers each harness build runs (`LSC_CPU_WORKERS`). Without
/// it lsc2 starts one per CPU, up to 64, and its idle workers' CPU time counts
/// against `BUILD_LIMIT`, so the limit measured the host, not the build.
/// lib/sqlite/harness/slt, cold, took 31 to 32 s of CPU alone on 64 CPUs
/// in 3.9 to 4.3 s by the clock, and 8.8 to 11.1 s at 2 to 4 workers in
/// 4.5 to 5.8 s; with all 13 builds at once on 256 CPUs, 65.5 s at the
/// default and 10.4 to 11.1 s at 4, in 4.2 to 4.6 s either way. On
/// our CI's loaded 256-CPU hosts it took 122 to 127 s, 72 s of it in the
/// kernel, and failed this test at 12:00, 6:40 and 8:15 PM ET Nov 24 2026
/// (passing alone from the cache each time). Four, not two, as
/// tests/support/pick_jobs.rs gives a CI test thread: the builds here run
/// at once, and four kept slt's clock time nearest the default's.
const BUILD_WORKERS: &str = "4";

/// The harness packages that keep no package.lock, and the test of each
/// that copies it out, locks it against its lib and builds it. Each test
/// is named in full, so a change to one runs this file too (our CI's rule
/// 7). A harness
/// with no lock cannot build in place, so `every_lib_harness_builds`
/// leaves these to their tests; one not in this table fails it, with
/// lsc's word that its package.lock does not exist.
const BUILT_BY_THEIR_TESTS: &[(&str, &str)] = &[
    ("lib/search/harness", "tests/l4_search.rs"),
    ("lib/tls_roots/harness", "tests/l8_tls_roots.rs"),
    ("lib/which/harness", "tests/l5_which.rs"),
];

/// Harness packages the search must find, so a search that found none
/// would not pass.
const KNOWN: &[&str] = &["lib/jobs/harness/storebench", "lib/oslog/harness", "lib/wasm/harness/bench"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test under `CARGO_TARGET_TMPDIR`. A passing
/// test removes it; a failing one leaves it.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib_harnesses")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The harness packages under `lib`, as paths from its parent, sorted: each
/// `<lib>/harness` that holds a package.lsc, else each
/// `<lib>/harness/<name>` that does. A harness folder with no package.lsc,
/// such as lib/tls's, holds sources its tests build, and is not one.
fn harness_packages(lib: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(lib).unwrap() {
        let entry = entry.unwrap();
        let harness = entry.path().join("harness");
        if !harness.is_dir() {
            continue;
        }
        let name = format!("lib/{}/harness", entry.file_name().to_str().unwrap());
        if harness.join("package.lsc").is_file() {
            found.push(name);
            continue;
        }
        for inner in std::fs::read_dir(&harness).unwrap() {
            let inner = inner.unwrap();
            if inner.path().join("package.lsc").is_file() {
                found.push(format!("{name}/{}", inner.file_name().to_str().unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// The command `build` runs: `compiler` building `package`, a path from
/// `base`, into `target`, at `BUILD_WORKERS` CPU workers.
fn build_command(compiler: &str, base: &Path, package: &str, target: &Path) -> Command {
    let mut command = Command::new(compiler);
    command
        .current_dir(base)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CPU_WORKERS", BUILD_WORKERS)
        .args(["build", package, "-o"])
        .arg(target)
        .stdin(Stdio::null());
    command
}

/// Builds `package`, a path from `base`, into `out`, or says why not.
fn build(base: &Path, package: &str, out: &Path) -> Result<(), String> {
    let target = out.join(package.replace('/', "_"));
    let what = format!("{package}: lsc build {package}");
    let mut command = build_command(lsc_test_compiler::path(), base, package, &target);
    let output = cpu_limit::run(&mut command, BUILD_LIMIT).map_err(|e| format!("{what} {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    if !target.is_file() {
        return Err(format!("{what} succeeded but wrote no {}", target.display()));
    }
    Ok(())
}

/// Builds each of `packages`, paths from `base`, at once into `out`, and
/// returns what each that failed said, in their order.
fn unbuilt(base: &Path, packages: &[String], out: &Path) -> Vec<String> {
    std::fs::create_dir_all(out).unwrap();
    std::thread::scope(|scope| {
        let builds: Vec<_> =
            packages.iter().map(|package| scope.spawn(move || build(base, package, out))).collect();
        builds.into_iter().filter_map(|build| build.join().unwrap().err()).collect()
    })
}

#[test]
fn every_lib_harness_builds() {
    let packages = harness_packages(&root().join("lib"));
    for known in KNOWN {
        assert!(packages.iter().any(|p| p == known), "found no {known} in {packages:?}");
    }
    let own: Vec<String> = packages
        .into_iter()
        .filter(|p| !BUILT_BY_THEIR_TESTS.iter().any(|(harness, _)| harness == p))
        .collect();
    let out = scratch("built");
    let failures = unbuilt(&root(), &own, &out);
    assert!(
        failures.is_empty(),
        "{} of {} lib harnesses did not build (each is a program lsc test skips, \
         run by hand):\n\n{}",
        failures.len(),
        own.len(),
        failures.join("\n\n")
    );
    std::fs::remove_dir_all(&out).unwrap();
}

/// `BUILD_LIMIT` leaves the costliest build room on a loaded CI host with
/// two threads per core (`cpu_limit::LOADED_SMT_FACTOR`), and each build
/// runs a fixed number of CPU workers, so the limit does not grow with
/// the host's CPUs (`BUILD_WORKERS`: the Nov 24 2026 flakes).
#[test]
fn the_build_limit_leaves_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        BUILD_LIMIT >= QUIET_LARGEST_BUILD * factor,
        "BUILD_LIMIT is {BUILD_LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST_BUILD:?} the costliest build takes alone"
    );
    let workers: u32 = BUILD_WORKERS.parse().unwrap();
    assert!((1..=8).contains(&workers), "BUILD_WORKERS is {workers}: keep it a small fixed count");
    let command = build_command("lsc", Path::new("/"), "lib/x/harness", Path::new("/x"));
    let set: Vec<_> = command.get_envs().filter(|(name, _)| *name == "LSC_CPU_WORKERS").collect();
    assert_eq!(
        set,
        [(std::ffi::OsStr::new("LSC_CPU_WORKERS"), Some(std::ffi::OsStr::new(BUILD_WORKERS)))],
        "each harness build must set LSC_CPU_WORKERS, or its CPU limit measures the host's CPUs again"
    );
}

#[test]
fn each_harness_left_to_its_test_is_one_that_test_builds() {
    let packages = harness_packages(&root().join("lib"));
    for (harness, test) in BUILT_BY_THEIR_TESTS {
        assert!(packages.iter().any(|p| p == harness), "{harness} is no harness package now: drop it");
        assert!(
            !root().join(harness).join("package.lock").exists(),
            "{harness} has a package.lock now, so every_lib_harness_builds can build it: drop it"
        );
        let source = std::fs::read_to_string(root().join(test)).unwrap();
        assert!(source.contains(harness), "{test} no longer names {harness}");
    }
}

#[test]
fn a_harness_that_does_not_build_is_named_with_what_lsc_said() {
    let base = scratch("fixture");
    let manifest = |name: &str| {
        format!(
            "Package(\n  name: \"me/{name}\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: []\n)\n"
        )
    };
    let fine = "fn main[log]():\n  _ <= log.out(\"built\")\n";
    let broken = "fn main[log]():\n  _ <= log.out(undefined_name())\n";
    for (folder, main) in
        [("lib/good/harness", fine), ("lib/pair/harness/broken", broken), ("lib/pair/harness/fine", fine)]
    {
        let directory = base.join(folder);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("package.lsc"), manifest(&folder.replace('/', "_"))).unwrap();
        std::fs::write(directory.join("main.lsc"), main).unwrap();
        let mut lock = Command::new(lsc_test_compiler::path());
        lock.current_dir(&directory)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .args(["pkg", "lock", "."])
            .stdin(Stdio::null());
        let output = cpu_limit::run(&mut lock, BUILD_LIMIT).unwrap();
        assert!(
            output.status.success(),
            "lsc pkg lock {folder}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    // A lib with no harness, and a harness folder with no package.
    std::fs::create_dir_all(base.join("lib/plain")).unwrap();
    std::fs::create_dir_all(base.join("lib/files/harness")).unwrap();
    std::fs::write(base.join("lib/files/harness/notes.md"), "Not a package.\n").unwrap();

    let packages = harness_packages(&base.join("lib"));
    assert_eq!(packages, ["lib/good/harness", "lib/pair/harness/broken", "lib/pair/harness/fine"]);
    let out = base.join("out");
    let failures = unbuilt(&base, &packages, &out);
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].starts_with("lib/pair/harness/broken: lsc build"), "{}", failures[0]);
    assert!(failures[0].contains("undefined_name"), "{}", failures[0]);
    assert!(out.join("lib_good_harness").is_file() && out.join("lib_pair_harness_fine").is_file());
    std::fs::remove_dir_all(&base).unwrap();
}
