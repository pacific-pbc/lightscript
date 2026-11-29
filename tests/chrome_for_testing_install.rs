//! tools/chrome-for-testing/install.lsc puts the pinned Chrome for Testing on a Linux host: the
//! host fetches it from Google's CDN itself, checks the zip's sha256 against the pin, and keeps
//! each build in a versioned cache under /opt/chrome-for-testing, linked at
//! /opt/chrome-for-testing/chrome-linux64, where tests/support/chrome.rs and
//! the browser host's tests looked until they moved out (Nov 28 2026). Its own test, tools/chrome-for-testing/test_install.lsc, runs
//! in `lsc test tools`, as this file once ran it. These test
//! tests/support/chrome.rs, the Rust that finds that Chrome for the Rust browser tests: how it
//! reads install.lsc's pin, picks a folder and judges a cache.
use std::path::PathBuf;

#[path = "support/chrome.rs"]
mod chrome;

// tests/support/chrome.rs uses it (`super::lsc_test_compiler`).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

/// tests/support/chrome.rs reads the pin from install.lsc when the tests are built, and uses
/// Chrome for Testing in /opt or a cache only when it is that version: a pin it misread would
/// send every host to fetch it again.
#[test]
fn the_tests_read_install_lscs_pin_as_a_version() {
    let pin = chrome::pinned_version();
    let source = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/chrome-for-testing/install.lsc"),
    )
    .expect("read install.lsc");
    assert!(source.contains(&format!("\nconst pinned_version = \"{pin}\"\n")), "pin {pin:?}");
}

/// A fake Chrome at `<root>/<folder>/chrome` that prints `version` as Chrome for Testing does.
fn fake_chrome(root: &std::path::Path, folder: &str, version: &str) {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let chrome = dir.join("chrome");
    std::fs::write(&chrome, format!("#!/bin/sh\necho 'Google Chrome for Testing {version} '\n")).unwrap();
    std::fs::set_permissions(&chrome, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A new folder for one test, under `CARGO_TARGET_TMPDIR`.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cft-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The tests use the pin's own folder, `<root>/<pin>/chrome-linux64`, whichever version the link
/// `<root>/chrome-linux64` names (a lane on another pin may have moved it), so they fetch
/// nothing then; with no pin folder, a link to another version is not used, and is called stale.
#[test]
fn the_tests_take_the_pins_own_folder_before_the_link() {
    let pin = chrome::pinned_version();
    let root = scratch("pinned-under");
    fake_chrome(&root, &format!("{pin}/chrome-linux64"), pin);
    fake_chrome(&root, "1.0.0.0/chrome-linux64", "1.0.0.0");
    std::os::unix::fs::symlink("1.0.0.0/chrome-linux64", root.join("chrome-linux64")).unwrap();
    let mut stale = false;
    let found = chrome::pinned_under(&root, pin, &mut stale);
    assert_eq!(found, Some(root.join(pin).join("chrome-linux64/chrome")));
    assert!(!stale, "the pin's folder was there");

    std::fs::remove_dir_all(root.join(pin)).unwrap();
    let mut stale = false;
    assert_eq!(chrome::pinned_under(&root, pin, &mut stale), None, "the link names 1.0.0.0");
    assert!(stale, "a link to another version is stale");

    std::fs::remove_file(root.join("chrome-linux64")).unwrap();
    fake_chrome(&root, "chrome-linux64", pin);
    let mut stale = false;
    let found = chrome::pinned_under(&root, pin, &mut stale);
    assert_eq!(
        found,
        Some(root.join("chrome-linux64/chrome")),
        "an older install, a plain folder of the pin"
    );
    assert!(!stale);
    std::fs::remove_dir_all(&root).unwrap();
}

/// A cache is used only when it, and each folder above it, is safe from other users: the cache
/// this user's and not group- or world-writable, each folder above this user's or root's and
/// writable by others only when sticky (/var/tmp). Linux only: elsewhere no cache is used.
#[test]
fn a_cache_under_a_folder_others_can_write_is_not_used() {
    use std::os::unix::fs::PermissionsExt;
    if !cfg!(target_os = "linux") {
        assert!(!chrome::ours(&std::env::temp_dir()), "ours reads /proc/self, so is false off Linux");
        eprintln!("skipped: the cache is used on Linux only");
        return;
    }
    let mode = |dir: &std::path::Path, mode: u32| {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    // Under /tmp (root's, sticky), not the target folder, whose parents a runner's umask may
    // have left group-writable; a name no one else has, removed even when the test fails.
    struct Removed(PathBuf);
    impl Drop for Removed {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let nanos =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let base = Removed(PathBuf::from(format!("/tmp/cft-ours-{}-{nanos}", std::process::id())));
    let base = &base.0;
    std::fs::create_dir(base).unwrap();
    mode(base, 0o755);
    let above = base.join("above");
    let cache = above.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    mode(&above, 0o755);
    mode(&cache, 0o755);
    assert!(chrome::ours(&cache), "{} and the folders above it are safe", cache.display());
    mode(&cache, 0o775);
    assert!(!chrome::ours(&cache), "a group-writable cache");
    mode(&cache, 0o755);
    mode(&above, 0o777);
    assert!(!chrome::ours(&cache), "a world-writable folder above it");
    mode(&above, 0o1777);
    assert!(chrome::ours(&cache), "a sticky folder above it, as /var/tmp is");
    mode(&above, 0o755);
    let link = base.join("link");
    std::os::unix::fs::symlink(&cache, &link).unwrap();
    assert!(!chrome::ours(&link), "a link to a cache");
}
