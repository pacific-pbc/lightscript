//! `RemovedDirs`: the directories a test made, removed when the test ends,
//! whether it passes or fails. Two trees our tests left under
//! `target/tmp` kept lane dirs from being cleaned:
//! `a_renamed_child_never_leads_out` (tests/open_beneath.rs) made a tree
//! more than 128 directories deep, which the PR job runner's clean refused then, and
//! `list_names_follow_fs_list` (tests/file_handle.rs) a file whose name is
//! not UTF-8. Rust's `remove_dir_all` removes both
//! (`removed_dirs_go_when_a_test_panics` in tests/open_beneath.rs).
//!
//! A test adds each directory it made (`add`) and, when it is done with
//! them, calls `check`, which tries to remove every one and then fails the
//! test, naming each, if any removal failed. A test that fails before
//! `check` drops the value as it unwinds, which tries to remove each
//! directory too. A test process killed by a signal, such as one past its
//! timeout, removes nothing.
//!
//! A test file loads it with `#[path = "support/removed_dirs.rs"] mod
//! removed_dirs;`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// The directories a test made, removed by `check` or on drop.
#[derive(Default)]
pub struct RemovedDirs {
    paths: RefCell<Vec<PathBuf>>,
}

impl RemovedDirs {
    /// Removes `path`, a directory this test made, at the end.
    pub fn add(&self, path: &Path) {
        self.paths.borrow_mut().push(path.to_path_buf());
    }

    /// Tries to remove every directory added, then panics, naming each
    /// one whose removal failed, if any did.
    pub fn check(self) {
        let paths = std::mem::take(&mut *self.paths.borrow_mut());
        let failed: Vec<String> = paths
            .iter()
            .filter_map(|path| {
                std::fs::remove_dir_all(path).err().map(|e| format!("{}: {e}", path.display()))
            })
            .collect();
        assert!(failed.is_empty(), "not removed: {}", failed.join("; "));
    }
}

impl Drop for RemovedDirs {
    fn drop(&mut self) {
        for path in std::mem::take(&mut *self.paths.borrow_mut()) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}
