//! Leaves a test's tree readable by its owner, even when the test fails.
//!
//! A test that locks a folder (mode 0, or 0300, or runs a program under
//! umask 777) leaves it in its tree under `CARGO_TARGET_TMPDIR`, inside the
//! lane's cargo target dir, until that dir is removed. Nothing can list or
//! empty such a folder until its mode changes back: on Nov 9 (UTC)
//! a disk-space guard's walk on a CI host could not list fs_write_ops's `made`, and
//! `du` and `find` stop there too. `Readable::new(root)` restores the tree
//! when it is dropped, at the test's end or by a panic, and
//! `unreadable(root)` lists what is still locked, so a test can assert
//! there is nothing.
// Each test file uses only some of these.
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Gives every folder under `root` (and `root`) its owner's rwx and every
/// file its owner's rw back when dropped. Links are never followed.
pub struct Readable(PathBuf);

impl Readable {
    pub fn new(root: &Path) -> Readable {
        Readable(root.to_path_buf())
    }
}

impl Drop for Readable {
    fn drop(&mut self) {
        restore(&self.0);
    }
}

/// Gives every folder under `root` its owner's rwx, and every file its
/// owner's rw, keeping the other bits. Links are never followed, and what
/// another user owns, or what has gone, is left as it is.
pub fn restore(root: &Path) {
    let mut todo = vec![root.to_path_buf()];
    while let Some(path) = todo.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let kind = meta.file_type();
        let mode = meta.permissions().mode() & 0o7777;
        let wanted = if kind.is_dir() {
            mode | 0o700
        } else if kind.is_file() {
            mode | 0o600
        } else {
            continue;
        };
        if wanted != mode {
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(wanted));
        }
        if kind.is_dir()
            && let Ok(entries) = std::fs::read_dir(&path)
        {
            todo.extend(entries.flatten().map(|e| e.path()));
        }
    }
}

/// The folders under `root` (and `root`) that lack their owner's rwx, and
/// the files that lack their owner's rw. Links are never followed.
pub fn unreadable(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(path) = todo.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let kind = meta.file_type();
        let mode = meta.permissions().mode();
        if kind.is_dir() {
            if mode & 0o700 != 0o700 {
                out.push(path.clone());
            }
            if let Ok(entries) = std::fs::read_dir(&path) {
                todo.extend(entries.flatten().map(|e| e.path()));
            }
        } else if kind.is_file() && mode & 0o600 != 0o600 {
            out.push(path);
        }
    }
    out.sort();
    out
}
