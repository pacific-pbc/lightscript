//! An lsc whose runtime is this checkout's with changes made, for tests
//! that force a runtime path no input reaches. Moved here
//! from the copies each test file kept. The files that use it:
//!
//! - `patched_lsc` and `Change`: proc_exec_fork, os_sandbox,
//!   proc_start_stdio_streams, stdio_terminal, confined_cache_home, users_home;
//! - `runtime_home`: compiler_lsc_secrets, compiler_lsc_map_hash,
//!   fs_watch, secret_scan (`probed_home`, `bench_home`), secret_registry,
//!   compiler_lsc_signal_stacks, stack_pages, runtime_worker_close_guard,
//!   runtime_read_bytes_limit, link_count, stream_peer_address_format,
//!   patched_runtime_home, runtime_heap_release_check.
//!
//! lsc's stage 1 (tests/support/lsc.rs) carries no runtime. It reads the
//! runtime/ of the nearest directory above its executable that has one
//! (compiler/lsc/home.lsc and units_read.lsc, `readUnits`). So the home
//! gets a copy of runtime/ to change, links to this checkout's lib/,
//! compiler/ and docs/ (by the checkout's canonical path), and stage 1 in
//! its bin/: a copy of its own on macOS (`place_by_copy`), a hard link
//! elsewhere (`place`; tests/support/shared_build.rs). The compiler under test
//! (`LSC_TEST_COMPILER`, which our CI builds with its runtime carried)
//! would read its own copy and ignore the change.
//!
//! A test binary that loads this module also declares `shared_lsc`
//! (tests/support/lsc.rs), whose stage 1 it uses, under the same cfg or
//! a wider one: `runtime_home` names it, so the module does not compile
//! where it is missing.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// One change to a runtime file: `old`, found exactly once, becomes `new`.
pub struct Change {
    pub file: &'static str,
    pub old: &'static str,
    pub new: &'static str,
}

/// Stage 1 in a new home, `home`, whose runtime/ is this checkout's with
/// `edit` run on it (it gets the home's runtime/ folder). The path of the
/// home's compiler.
pub fn runtime_home(home: &Path, edit: impl FnOnce(&Path)) -> PathBuf {
    let root = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
    let runtime = home.join("runtime");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    for part in ["lib", "compiler", "docs"] {
        std::os::unix::fs::symlink(root.join(part), home.join(part)).unwrap();
    }
    for entry in std::fs::read_dir(root.join("runtime")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, runtime.join(path.file_name().unwrap())).unwrap();
        }
    }
    edit(&runtime);
    let compiler = crate::shared_lsc::lsc_unbound();
    let placed = home.join("bin/lsc");
    // On macOS, a copy of its own, never a hard link: stage 1 finds its
    // runtime/ by its own path, and there that path (proc_pidpath,
    // runtime/darwin.lsc `systemProgramPath`) can name another link of the
    // same file, so two homes linked to one build crossed, one building
    // with the other's runtime (tests/users_home.rs on a macOS CI host, Nov
    // 27, 2026). `place_by_copy` writes a new file and renames it into place,
    // never copying onto a link of the shared build. On Linux, where
    // /proc/self/exe names the path it was run by, the hard link stays: it
    // costs nothing, where a copy of stage 1 (about 40 MB, with an fsync) for
    // each home would (tests/support/shared_build.rs, `place`;
    // tests/patched_runtime_home.rs checks the copy on macOS and the link on
    // Linux).
    if cfg!(target_os = "macos") {
        crate::shared_lsc::place_by_copy(compiler, &placed);
    } else {
        crate::shared_lsc::place(compiler, &placed);
    }
    placed
}

/// `runtime_home` in `dir`/home with each of `changes` made, in order, to
/// the home's copy, so two changes to one file both hold.
pub fn patched_lsc(dir: &Path, changes: &[&Change]) -> PathBuf {
    runtime_home(&dir.join("home"), |runtime| {
        for change in changes {
            let path = runtime.join(change.file);
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                text.matches(change.old).count(),
                1,
                "runtime/{} has {:?} once",
                change.file,
                change.old
            );
            std::fs::write(&path, text.replace(change.old, change.new)).unwrap();
        }
    })
}
