//! tests/support/patched_runtime.rs's `runtime_home` puts stage 1 in each
//! home as a copy of its own on macOS and as a hard link elsewhere. On
//! macOS stage 1 finds its runtime/ by its own path, which there can name
//! another link of the same file, so two linked homes built with each other's
//! runtime (tests/users_home.rs on a macOS CI host, Nov 27, 2026).
//! This checks the placed file directly, so a return to a hard link on macOS
//! fails every run, not by timing.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::os::unix::fs::MetadataExt;

#[test]
fn each_home_gets_its_own_stage_1_on_macos_and_a_link_elsewhere() {
    // Under the target's scratch folder, as the real callers put their
    // homes (tests/os_sandbox.rs), on the shared build's file system.
    let base = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("patched-runtime-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let shared = std::fs::metadata(shared_lsc2::lsc2_unbound()).unwrap();
    let first = patched_runtime::runtime_home(&base.join("a"), |_| {});
    let second = patched_runtime::runtime_home(&base.join("b"), |_| {});
    let (a, b) = (std::fs::metadata(&first).unwrap(), std::fs::metadata(&second).unwrap());
    assert_eq!(a.len(), shared.len(), "{} is all of stage 1", first.display());
    assert_eq!(b.len(), shared.len(), "{} is all of stage 1", second.display());
    let same = |m: &std::fs::Metadata| m.dev() == shared.dev() && m.ino() == shared.ino();
    if cfg!(target_os = "macos") {
        assert!(!same(&a) && !same(&b), "a home's stage 1 is a link of the shared build");
        assert_eq!(a.nlink(), 1, "{} has another name", first.display());
        assert_eq!(b.nlink(), 1, "{} has another name", second.display());
    } else {
        // On one file system, `place` links: nothing copied.
        assert_eq!(
            shared.dev(),
            std::fs::metadata(&base).unwrap().dev(),
            "the shared build and CARGO_TARGET_TMPDIR are on different file systems, so `place` copies and this checks nothing"
        );
        assert!(same(&a) && same(&b), "a home's stage 1 is a copy, not a link, off macOS");
    }
    let _ = std::fs::remove_dir_all(&base);
}
