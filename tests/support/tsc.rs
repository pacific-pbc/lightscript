//! TypeScript's compiler for the tests that type-check a library's
//! declarations (`<out>.d.mts`) under `tsc --strict`: tests/js_target.rs,
//! tests/node_export_unions.rs, tests/node_interface_objects.rs,
//! tests/node_js_values.rs and tests/js_page_build.rs.
//!
//! `tsc()` is `LSC_TSC` if set, else a CI runner's TypeScript at
//! `$LSC_CI_HOME/typescript` (`RUNNER_TSC`), else TypeScript at
//! `PINNED_TSC`, else the repo's own copy (`TARBALL`) unpacked under
//! `CARGO_TARGET_TMPDIR`, else `tsc` on `PATH`. The repo's copy is checked
//! against `TARBALL_SHA256` each time it is reached, and a copy that does
//! not match fails the test, wherever it runs, rather than falling back to
//! `tsc` on PATH. It is unpacked only where `node` runs, since its `tsc`
//! runs on `node`. Nothing fetches TypeScript from npm. With none that runs,
//! it prints a `skipped:` line and the
//! test returns, except where a missing `tsc` must fail: with
//! `LSC_REQUIRE_TSC=1`, and on a CI runner (`LSC_CI_HOME` is set by its
//! env file, as in tests/support/chrome.rs) while `RUNNERS_HAVE_TSC` is true.
#![allow(dead_code)]

#[path = "sha256.rs"]
mod sha256;

// support/ci.rs, loaded once at each test binary's crate root.
use crate::ci;

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// Where a CI runner may keep TypeScript, under its `LSC_CI_HOME`:
/// the tarball `TARBALL` holds, unpacked into `$LSC_CI_HOME/typescript` by
/// the CI user. Every runner had it from Nov 6 and 7 2026 until Nov 7,
/// when the installs were removed: runners now unpack `TARBALL` like any
/// host, and our CI's gate checks only that `node` runs there.
/// An install, if one is made,
/// still comes first.
pub const RUNNER_TSC: &str = "typescript/bin/tsc";

/// Where any other host may keep the same TypeScript: the tarball unpacked
/// into /opt/typescript, as Chrome for Testing is at /opt/chrome-for-testing.
pub const PINNED_TSC: &str = "/opt/typescript/bin/tsc";

/// TypeScript 5.9.3 in the repo, so that no test and no host fetches it
/// from the npm registry: npm's
/// `typescript-5.9.3.tgz` byte for byte. Our CI syncs the worktree to every
/// runner, and each build host has a checkout, so every host has it with no
/// forge credential, which runners and build hosts don't hold.
pub const TARBALL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/typescript-5.9.3.tgz");

/// The sha256 of `TARBALL`, npm's `typescript-5.9.3.tgz`; the registry's
/// sha512 integrity value agrees.
pub const TARBALL_SHA256: &str = "10e108c9cf7d5f2879053dff18515fb405abf2ccef63eaaf017d9c571687a1d3";

/// Whether every CI runner can run TypeScript (our CI's gate checks
/// that `node` runs there, which runs `TARBALL`'s `tsc`), so that a missing
/// `tsc` there fails the test rather than skipping it.
const RUNNERS_HAVE_TSC: bool = true;

/// Where `tsc()` unpacks `TARBALL`: one folder per checkout's target
/// directory, which a runner keeps from run to run.
pub fn cache() -> PathBuf {
    target_tmpdir().join("typescript")
}

/// The file in each unpacked folder that holds the whole sha256 of the
/// tarball it came from (the folder's name has only its first 16 digits),
/// written before the folder is renamed into place. Each use sets its
/// modification time, for `remove_unused`.
pub const MARKER: &str = ".tarball-sha256";

/// The file that asks our CI's prepare to keep `cache()` from run to run:
/// tests/support/shared_build.rs's `KEEP_MARKER`, the same name.
pub const KEEP_MARKER: &str = ".keep-across-runs";

/// How long an unpack of another tarball stays after its last use, as
/// tests/support/shared_build.rs keeps a build: a checkout of another pin
/// that shares this target directory may still use it.
pub const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// How to get a `tsc` that runs, for the failure.
fn remedy() -> String {
    "put a `node` that runs on PATH, which the repo's TypeScript 5.9.3 (tests/support/typescript-5.9.3.tgz, \
     unpacked by the tests themselves) runs on, or set LSC_TSC to a `tsc` that runs"
        .to_string()
}

/// What `tsc()` reads from the environment.
pub struct Env {
    /// `LSC_TSC`, unless it is unset or empty, made absolute if it is a
    /// relative path (not a bare name for PATH): the tests run it in a
    /// directory of their own.
    pub lsc_tsc: Option<OsString>,
    /// `LSC_CI_HOME`, unless it is unset or empty: a CI runner, which
    /// keeps TypeScript under it.
    pub ci_home: Option<PathBuf>,
    /// Whether `LSC_REQUIRE_TSC` is `1`.
    pub require_tsc: bool,
}

impl Env {
    pub fn current() -> Env {
        Env {
            lsc_tsc: std::env::var_os("LSC_TSC").filter(|v| !v.is_empty()).map(absolute),
            ci_home: ci::ci_home().map(PathBuf::from),
            require_tsc: std::env::var_os("LSC_REQUIRE_TSC").is_some_and(|v| v == "1"),
        }
    }
}

/// TypeScript's compiler, or `None` after a `skipped:` line on stderr.
/// Panics, saying why, where a missing `tsc` must fail, and wherever the
/// repo's copy is reached and does not match its sha256 or unpack.
pub fn tsc() -> Option<PathBuf> {
    let cache = cache();
    let repo = || from_repo(Path::new(TARBALL), TARBALL_SHA256, &cache, runs(Path::new("node")));
    match find(&Env::current(), RUNNERS_HAVE_TSC, repo, runs) {
        Ok(Some(tsc)) => Some(tsc),
        Ok(None) => {
            eprintln!(
                "skipped: no TypeScript compiler runs (LSC_TSC is unset, and {PINNED_TSC}, the repo's TypeScript 5.9.3 under {} and `tsc` on PATH do not run; each needs `node` on PATH)",
                cache.display()
            );
            None
        }
        Err(why) => panic!("{why}"),
    }
}

/// What `tsc()` decides in `env`, where `repo` gives the repo's copy as
/// `from_repo` does (its unpacked `tsc`, `None` when no `node` runs to run
/// it, or why it fails), `runs` says whether a `tsc` runs and
/// `runners_have_tsc` is `RUNNERS_HAVE_TSC`: `Ok(Some)` with the `tsc` to
/// use, `Ok(None)` to skip, or `Err` with why the test fails instead. An
/// `LSC_TSC` that does not run always fails: it was set on purpose. So does
/// an `Err` from `repo`, which is called only when no installed `tsc` runs.
pub fn find(
    env: &Env,
    runners_have_tsc: bool,
    repo: impl FnOnce() -> Result<Option<PathBuf>, String>,
    runs: impl Fn(&Path) -> bool,
) -> Result<Option<PathBuf>, String> {
    let ci_home = env.ci_home.as_deref();
    if let Some(path) = &env.lsc_tsc {
        let path = PathBuf::from(path);
        if runs(&path) {
            return Ok(Some(path));
        }
        return Err(format!(
            "LSC_TSC={} does not run `--version`: unset it to use TypeScript 5.9.3 from the repo, or {}",
            path.display(),
            remedy()
        ));
    }
    let runner = ci_home.map(|home| home.join(RUNNER_TSC));
    let installed: Vec<PathBuf> = runner.iter().cloned().chain([PathBuf::from(PINNED_TSC)]).collect();
    if let Some(found) = installed.iter().find(|tsc| runs(tsc)) {
        return Ok(Some(found.clone()));
    }
    let from_repo = repo()?;
    if let Some(tsc) = from_repo.as_ref().filter(|tsc| runs(tsc)) {
        return Ok(Some(tsc.clone()));
    }
    if runs(Path::new("tsc")) {
        return Ok(Some(PathBuf::from("tsc")));
    }
    let why = if env.require_tsc {
        "LSC_REQUIRE_TSC=1 is set".to_string()
    } else if let (Some(_), true) = (&runner, runners_have_tsc) {
        "this is a CI runner (LSC_CI_HOME is set), where the CI gate checks that `node` runs".to_string()
    } else {
        return Ok(None);
    };
    let repo_tried = match &from_repo {
        Some(tsc) => tsc.display().to_string(),
        None => "the repo's TypeScript 5.9.3 (not unpacked, as no `node` runs)".to_string(),
    };
    let tried: Vec<String> =
        installed.iter().map(|tsc| tsc.display().to_string()).chain([repo_tried]).collect();
    Err(format!(
        "no TypeScript compiler runs here (tried {}, and `tsc` on PATH; each needs `node` on PATH), and {why}, so the test fails instead of skipping: {}",
        tried.join(", "),
        remedy()
    ))
}

/// The repo's copy, for `find`: `tarball` checked against `sha256` and,
/// where `node` runs (`node`), unpacked under `cache`, with its `tsc`, as
/// `unpacked` does. Where no `node` runs, the unpacked `tsc` could not run
/// either, so this checks the sha256 alone and unpacks nothing: `None`. A
/// tarball that does not match fails the test either way. Each unpack or
/// reuse writes `KEEP_MARKER` into `cache`, again where it went missing.
pub fn from_repo(tarball: &Path, sha256: &str, cache: &Path, node: bool) -> Result<Option<PathBuf>, String> {
    if !node {
        return checked(tarball, sha256).map(|_| None);
    }
    let tsc = unpacked(tarball, sha256, cache)?;
    // Our CI's prepare keeps a folder of the lane's CARGO_TARGET_TMPDIR that
    // holds this file and clears the rest (the CI service's
    // `prepareScript`). A marker that can't be written costs only an unpack
    // next run.
    std::fs::File::create(cache.join(KEEP_MARKER)).ok();
    Ok(Some(tsc))
}

/// The bytes of `tarball`, or `Err`, for the test to fail with, when it is
/// missing or its sha256 is not `sha256`.
fn checked(tarball: &Path, sha256: &str) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(tarball)
        .map_err(|e| format!("cannot read the repo's TypeScript tarball {}: {e}", tarball.display()))?;
    let actual = sha256::hex(&sha256::digest(&bytes));
    if actual != sha256 {
        return Err(format!(
            "{} has sha256 {actual}, not the pinned {sha256}, so it is not the TypeScript the tests pin: \
             restore it from main (`git checkout origin/main -- tests/support/typescript-5.9.3.tgz`), \
             or pin the new tarball's sha256 in tests/support/tsc.rs",
            tarball.display()
        ));
    }
    Ok(bytes)
}

/// The `tsc` of `tarball`, unpacked into a folder under `cache` named by
/// `sha256`, once: the first process unpacks it under a file lock into a
/// folder of its own, writes `MARKER` there and renames that into place, so
/// no test runs a partial unpack, and the others wait for it and use it. The
/// tarball's sha256 is checked on every call, before any unpack, and the
/// bytes checked are the bytes unpacked. A folder is used only when its
/// marker names `sha256`, and each use marks it, so that a later unpack or
/// use removes the unpacks of other tarballs that no test used for `KEEP`
/// (`remove_unused`). `Err`, for the test to fail with, when the tarball is
/// missing, its sha256 is not `sha256`, or it does not unpack.
pub fn unpacked(tarball: &Path, sha256: &str, cache: &Path) -> Result<PathBuf, String> {
    let started = Instant::now();
    let bytes = checked(tarball, sha256)?;
    let short = sha256.get(..16).unwrap_or(sha256);
    let dest = cache.join(format!("typescript-{short}"));
    let tsc = dest.join("bin").join("tsc");
    let marker = dest.join(MARKER);
    if tsc.is_file() && std::fs::read_to_string(&marker).is_ok_and(|text| text.trim() == sha256) {
        mark_used(&marker);
        if unused(cache, &dest).is_empty() {
            return Ok(tsc);
        }
    }
    let failed = |what: &str, e: &dyn std::fmt::Display| format!("{what} {}: {e}", cache.display());
    std::fs::create_dir_all(cache).map_err(|e| failed("cannot make", &e))?;
    // The kernel drops the lock when `lock` drops, or when the process
    // ends, however it ends.
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(cache.join("lock"))
        .map_err(|e| failed("cannot open the lock in", &e))?;
    lock.lock().map_err(|e| failed("cannot lock", &e))?;
    let keep = tsc.is_file()
        && match std::fs::read_to_string(&marker) {
            Ok(text) => text.trim() == sha256,
            // An unpack by older code, which wrote no marker. It renamed
            // the folder into place only after the same sha256 check and a
            // whole unpack, so the folder takes the marker rather than a
            // second unpack, which could pull it out from under a test of an
            // older checkout that shares this target directory.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::write(&marker, sha256).map_err(|e| failed("cannot write a marker in", &e))?;
                true
            }
            Err(_) => false,
        };
    if keep {
        mark_used(&marker);
        remove_unused(cache, &dest);
        return Ok(tsc);
    }
    // A folder left by a process that stopped part way, a `dest` with no
    // `tsc` (removed by hand), or the unpack of another tarball whose sha256
    // starts with the same 16 digits: no one else unpacks while this process
    // holds the lock.
    std::fs::remove_dir_all(&dest).ok();
    for entry in std::fs::read_dir(cache).map_err(|e| failed("cannot read", &e))?.flatten() {
        if entry.file_name().to_string_lossy().starts_with("unpacking-") {
            std::fs::remove_dir_all(entry.path()).ok();
        }
    }
    let unpacking = cache.join(format!("unpacking-{}", std::process::id()));
    std::fs::create_dir_all(&unpacking).map_err(|e| failed("cannot make a folder in", &e))?;
    let untar = untar(bytes, &unpacking);
    let unpacked_tsc = unpacking.join("bin").join("tsc");
    let renamed = match untar {
        Ok(()) if unpacked_tsc.is_file() => std::fs::write(unpacking.join(MARKER), sha256)
            .map_err(|e| format!("cannot write {MARKER} in {}: {e}", unpacking.display()))
            .and_then(|()| {
                std::fs::rename(&unpacking, &dest)
                    .map_err(|e| format!("cannot rename {} to {}: {e}", unpacking.display(), dest.display()))
            }),
        Ok(()) => Err(format!("{} holds no bin/tsc", tarball.display())),
        Err(why) => Err(why),
    };
    if let Err(why) = renamed {
        std::fs::remove_dir_all(&unpacking).ok();
        return Err(format!("cannot unpack {} into {}: {why}", tarball.display(), cache.display()));
    }
    remove_unused(cache, &dest);
    // Straight to stderr, past the test harness's capture of `eprintln!`,
    // so that a run shows each unpack, as tests/support/shared_build.rs
    // shows each build.
    let line = format!(
        "tsc: unpacked {} (sha256 {sha256}, as pinned) into {} in {} ms\n",
        tarball.display(),
        dest.display(),
        started.elapsed().as_millis()
    );
    std::io::stderr().write_all(line.as_bytes()).ok();
    Ok(tsc)
}

/// Marks a use of the unpack whose marker is `marker`, for `remove_unused`.
/// A failed mark costs at most an unpack later, so it is not an error.
fn mark_used(marker: &Path) {
    if let Ok(file) = std::fs::File::open(marker) {
        file.set_modified(SystemTime::now()).ok();
    }
}

/// Each `typescript-*` folder in `cache` but `keep` that no test used for
/// `KEEP` (`used_within`): the unpacks of other tarballs, left by a pin
/// before or after this one.
pub fn unused(cache: &Path, keep: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("typescript-"))
        .map(|entry| entry.path())
        .filter(|path| path != keep && !used_within(path, KEEP))
        .collect()
}

/// Whether `folder` was used less than `age` ago: its marker's modification
/// time, which each use sets, or for a folder with no marker the folder's
/// own. A time in the future counts as a use.
fn used_within(folder: &Path, age: Duration) -> bool {
    let marker = folder.join(MARKER);
    let stamp = if marker.exists() { marker } else { folder.to_path_buf() };
    std::fs::metadata(stamp)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified.elapsed().ok().is_none_or(|elapsed| elapsed < age))
}

/// Removes each unpack in `cache` but `keep` that no test used for `KEEP`
/// (`unused`), so that a pin bump does not leave the old TypeScript, about
/// 23 MB, behind for good. The caller holds the lock, so no unpack is in
/// progress.
fn remove_unused(cache: &Path, keep: &Path) {
    for folder in unused(cache, keep) {
        std::fs::remove_dir_all(folder).ok();
    }
}

/// Unpacks the gzipped tar `bytes` into `dest`, without its top folder
/// (npm's `package/`), owned by this user.
fn untar(bytes: Vec<u8>, dest: &Path) -> Result<(), String> {
    let mut child = Command::new("tar")
        .args(["-xzf", "-", "--strip-components=1", "--no-same-owner", "-C"])
        .arg(dest)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    let mut stdin = child.stdin.take().expect("tar's stdin is piped");
    let output = std::thread::scope(|scope| {
        // tar may stop reading after an error of its own; its status and
        // stderr say why, so a failed write here says nothing more.
        scope.spawn(move || stdin.write_all(&bytes).ok());
        child.wait_with_output()
    })
    .map_err(|e| format!("tar: {e}"))?;
    if !output.status.success() {
        return Err(format!("tar {}: {}", output.status, String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(())
}

/// Whether `tsc --version` runs and succeeds.
pub fn runs(tsc: &Path) -> bool {
    Command::new(tsc)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `tsc` as given if it is a bare name, which `Command` looks up on PATH;
/// else made absolute against this directory.
fn absolute(tsc: OsString) -> OsString {
    let path = Path::new(&tsc);
    if path.parent().is_none_or(|parent| parent.as_os_str().is_empty()) {
        return tsc;
    }
    std::path::absolute(path).map(PathBuf::into_os_string).unwrap_or(tsc)
}
