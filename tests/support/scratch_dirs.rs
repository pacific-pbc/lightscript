//! Per-process scratch directories that go away when the process does, for
//! `homed_scratch` (tests/support/lsc2_build.rs) and, once, `scratch`
//! (tests/pr_files.rs, now the CI service's PR end-to-end tests, whose
//! harness removes and sweeps its own folders the same way),
//! and for tests/env_dirs_common/mod.rs's `fresh_in`, tests/node_fs.rs's
//! `own_root` and `fresh_in_tmpdir`, and tests/compiler_lsc2_n9.rs's
//! `prints_its_lines_from` (the guard only), and `exclusive`, whose
//! directories are not removed at exit, for tests/compiler_lsc2_n9.rs's
//! `scratch` and tests/scratch_dirs.rs's `test_root`. Before their cleanup was added,
//! `homed_scratch` and the former pr_files `scratch` helper left about
//! 1 GB under target/tmp per CI lane run, most of it the copies of lsc2
//! that test processes keep for their whole life in a `static`, filling
//! the shared CI hosts' disks. tests/scratch_dirs.rs tests this module.
//!
//! `fresh` creates its directory through `fresh_at` and `exclusive_with`,
//! which skips occupied names; `remove_at_exit` and `RemovedOnDrop` also accept caller-created
//! paths. A target directory may be shared by processes in another pid
//! namespace, where the same pid is another process: `exclusive` names a
//! directory for the pid and the time it was made, and makes it with
//! `create_dir`, so it never takes a name such a process holds. The
//! timestamp reduces name reuse; create_dir rejects occupied names, and
//! exit cleanup checks the held directory's identity: the exit removal
//! removes a path only while it is still the directory registered there,
//! which it holds open (the same device and inode), so a directory another
//! process made at a name this process freed early stays.
//!
//! A directory `fresh` makes is removed when the process exits (`atexit`,
//! so a process that keeps one in a `static` loses it only at the end),
//! also after a failed test, as libtest exits through `exit`. A process
//! killed by a signal, such as a test past its timeout, leaves its
//! directory, so a helper whose root is its own folder under `target/tmp`
//! (`homed_scratch`, tests/node_fs.rs's `own_root`) first calls
//! `sweep_once` on it, which removes the directories there named
//! `<name>-<digits>` whose own modification time (the directory's, not
//! its contents') is `LEFT_FOR` or more ago (`remove_left`). That sweep reads only that time, not whether
//! the pid still runs: a target directory may be shared by processes in
//! another pid namespace, where a live pid looks dead here. Nothing stops a
//! live process from keeping a directory that long without adding or
//! removing an entry at its top, and such a process would lose it; no test
//! here runs for anything near a day. `env_dirs_common::fresh_in` and
//! `node_fs::fresh_in_tmpdir` use the system temporary directory, which
//! these helpers do not sweep; target/tmp/scratch-dirs-tests is also
//! unswept. `compiler_lsc2_n9::scratch` sweeps matching directories in
//! target/tmp/compiler-lsc2-n9 once per process when their own
//! modification time is at least one day old.
//!
//! The sweep follows no link below `target/tmp`: a root that is itself a
//! link is not swept, and a link inside a root is never removed or entered.
//! The callers pick the roots. pr_files' `scratch` swept
//! `target/tmp/pr-files` and checked no folder above it beyond that root
//! check. `homed_scratch` (`sweep_homes`) checks `target/tmp/lsc2-homes`
//! and each home in it, skipping one that is a link, and each home's
//! `scratch` gets the root check. Limits: a link at or above `target/tmp`
//! is followed, as cargo follows it; and a link put in place between a
//! check and the read is not guarded against, as only test processes write
//! these folders.
//!
//! Deep trees. Every removal here is `std::fs::remove_dir_all`, which on
//! Linux and macOS walks a tree by its open directories (`openat`,
//! `unlinkat`), never by whole paths, so it removes a tree whose paths are
//! longer than PATH_MAX (4,096 bytes on Linux, 1,024 on macOS). A test that
//! makes such a tree (tests/env_dirs.rs's and tests/node_env_dirs.rs's
//! working directory at PATH_MAX, tests/node_fs.rs's `removeTree` bound,
//! tests/scratch_dirs.rs's own) holds a `RemovedOnDrop` for it, and the
//! first three also keep it under a directory from `fresh`, so it is gone
//! when the test ends, passed or failed; a killed process still leaves it.
//! One left behind outlives
//! the run in the temporary directory: on a Mac host, macOS moved such
//! a tree, a reviewer's, to a root-only folder at a reboot, and Time
//! Machine stopped on it with "name too long" on every backup since.
//! tests/scratch_dirs.rs checks the removal of a tree past PATH_MAX after a
//! panic, at exit and by the sweep, and that `exclusive` passes over a
//! directory another process with the same pid made.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, SystemTime};

unsafe extern "C" {
    fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
}

/// The directories registered for removal at exit, each with the
/// directory itself held open: while the original directory remains
/// open, a replacement has a different (device, inode) pair.
static MADE: Mutex<Vec<(PathBuf, std::fs::File)>> = Mutex::new(Vec::new());

/// The roots this process has swept.
static SWEPT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// `LEFT_FOR` is the minimum age of a directory's own modification time
/// for removal by `remove_left`.
pub const LEFT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// A new, empty directory from `exclusive_with` under `root`, removed
/// when this process exits. It sweeps nothing: a caller with a root of its own
/// sweeps it first (`sweep_once`); `fresh_in`, in the system's temporary
/// directory, does not.
pub fn fresh(root: &Path, name: &str) -> PathBuf {
    fresh_at(root, name, now_nanos())
}

/// `fresh` with the time `nanos` in its name, for a test that needs to
/// know the names it tries.
pub fn fresh_at(root: &Path, name: &str, nanos: u128) -> PathBuf {
    let directory = exclusive_with(root, name, std::process::id(), nanos);
    remove_at_exit(&directory);
    directory
}

/// `exclusive_with` with this process's id and the time now. Not removed
/// at exit: the caller removes it.
pub fn exclusive(root: &Path, name: &str) -> PathBuf {
    exclusive_with(root, name, std::process::id(), now_nanos())
}

/// Nanoseconds since 1970 by the system clock.
fn now_nanos() -> u128 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
}

/// A new, empty directory under `root` (made first if need be) that this
/// call alone made. Names are `<name>-<pid><nanoseconds><count>`, using a
/// nanosecond Unix timestamp and a decimal count padded to at least three
/// digits, still `<name>-<digits>` for the sweep; the count goes up from 0
/// while the name is taken. Each is made by `create_dir`, which fails
/// rather than take a directory that is there already, so the one it
/// returns belongs to no other process or call; one that is taken is left
/// as it is. The timestamp reduces name reuse; create_dir rejects occupied
/// names, and exit cleanup checks the held directory's identity.
pub fn exclusive_with(root: &Path, name: &str, pid: u32, nanos: u128) -> PathBuf {
    std::fs::create_dir_all(root).unwrap();
    let mut count = 0u64;
    loop {
        let directory = root.join(format!("{name}-{pid}{nanos}{count:03}"));
        match std::fs::create_dir(&directory) {
            Ok(()) => return directory,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => count += 1,
            Err(error) => panic!("{}: {error}", directory.display()),
        }
    }
}

/// Removes `directory`, and all it holds, when this process exits, as
/// `fresh` does its own: for a caller that names and makes its directories
/// itself. `directory` must exist (a directory, not a link): it is held
/// open until exit, and then removed only if the path is still that
/// directory (the same device and inode), so one that this process
/// removed early and another made at the same path is left alone.
pub fn remove_at_exit(directory: &Path) {
    static HOOKED: Once = Once::new();
    HOOKED.call_once(|| {
        assert_eq!(unsafe { atexit(remove_made) }, 0, "atexit");
    });
    assert!(real_dir(directory), "remove_at_exit: {} is not a directory", directory.display());
    let held = std::fs::File::open(directory)
        .unwrap_or_else(|error| panic!("remove_at_exit: {}: {error}", directory.display()));
    MADE.lock().unwrap_or_else(PoisonError::into_inner).push((directory.to_path_buf(), held));
}

/// Whether the directory at `path`, not following a link, is the one
/// `held` has open: the same device and inode.
fn still_held(path: &Path, held: &std::fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(at_path), Ok(open)) = (std::fs::symlink_metadata(path), held.metadata()) else { return false };
    at_path.file_type().is_dir() && at_path.dev() == open.dev() && at_path.ino() == open.ino()
}

/// Removes its directory, and all it holds, when dropped: at the end of
/// the test that holds it, and also when that test panics, as unwinding
/// drops it. A directory already gone is no failure.
pub struct RemovedOnDrop(pub PathBuf);

impl Drop for RemovedOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `remove_left(root, LEFT_FOR)`, once in this process for each `root`.
pub fn sweep_once(root: &Path) {
    let mut swept = SWEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if !swept.iter().any(|done| done == root) {
        swept.push(root.to_path_buf());
        remove_left(root, LEFT_FOR);
    }
}

extern "C" fn remove_made() {
    let made = std::mem::take(&mut *MADE.lock().unwrap_or_else(PoisonError::into_inner));
    for (directory, held) in made {
        if still_held(&directory, &held) {
            let _ = std::fs::remove_dir_all(&directory);
        }
    }
}

/// Whether `path` is a directory and not a link to one.
pub fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_dir())
}

/// Removes each directory in `root` named `<name>-<digits>` whose own
/// modification time is `left_for` or more ago: a process that made one
/// and was killed never removed it. A `root` that is a link is left alone;
/// in a root, it never follows a link and leaves files, links and other
/// names as they are.
pub fn remove_left(root: &Path, left_for: Duration) {
    if !real_dir(root) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((_, pid)) = name.to_str().and_then(|name| name.rsplit_once('-')) else { continue };
        if pid.is_empty() || !pid.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        // `DirEntry::metadata` does not follow a link, so a link is never a
        // directory here.
        let Ok(metadata) = entry.metadata() else { continue };
        let old = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age >= left_for);
        if metadata.is_dir() && old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}
