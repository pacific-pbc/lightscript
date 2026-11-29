//! tests/support/lsc2_build.rs's `.lsc-seed/lsc` (`SEED_FILE`): the
//! stage-1 compiler that our CI's Mac confinement step
//! and the host scheduler's seeded Mac uploads put at the tree's
//! top. `seed_file_in` gives its path only when it is a regular file its
//! owner can run and its sha256 is the pin's line for the host's target;
//! no `.lsc-seed`, or one with no `lsc`, gives `None` (the `lsc` on `PATH`,
//! as before); anything else stops the test, naming why. `pinned_sha256` reads the pin as the release bot writes it.

#[path = "support/lsc2_build.rs"]
mod lsc2_build;

#[path = "support/sha256.rs"]
mod sha256;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const TARGET: &str = "aarch64-apple-darwin";

/// A fresh folder for `name` under this binary's scratch folder, made new.
fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("support_lsc2_seed")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("release-hashes")).unwrap();
    dir
}

/// The sha256 of `bytes` as the pin writes it, by the tests' own copy
/// (tests/support/sha256.rs), as lsc2_build.rs's shared_build.rs hashes.
fn sum(bytes: &[u8]) -> String {
    sha256::hex(&sha256::digest(bytes))
}

/// A checkout at `dir` whose pin names `darwin` as its Mac line ("" for
/// none) and holds `seed` at its top with `mode`.
fn checkout(dir: &Path, darwin: &str, seed: Option<(&[u8], u32)>) {
    let mut pin = String::from(
        "# The lsc release that builds this commit's compiler.\nrelease = \"lsc-e9e598fa\"\n\
         commit = \"e9e598fac0681a848d2139273fbdcbed658a86e1\"\n\
         x86_64-unknown-linux-gnu = \"0d9dacaca2561b2b10d4dd021ec187f0b8dd54c4421a95ecbd8bf1c61824960c\"\n",
    );
    if !darwin.is_empty() {
        pin.push_str(&format!("{TARGET} = \"{darwin}\"\n"));
    }
    std::fs::write(dir.join("release-hashes/bootstrap.pin"), pin).unwrap();
    if let Some((bytes, mode)) = seed {
        std::fs::create_dir_all(dir.join(lsc2_build::SEED_DIR)).unwrap();
        let file = dir.join(lsc2_build::SEED_FILE);
        std::fs::write(&file, bytes).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

/// The message `seed_file_in(dir, target)` panics with; it must panic.
fn panic_of(dir: &Path, target: Option<&str>) -> String {
    let dir = dir.to_path_buf();
    let target = target.map(str::to_string);
    let caught = std::panic::catch_unwind(move || lsc2_build::seed_file_in(&dir, target.as_deref()));
    let payload = caught.expect_err("seed_file_in did not stop the test");
    if let Some(s) = payload.downcast_ref::<String>() {
        return s.clone();
    }
    payload.downcast_ref::<&str>().map(|s| s.to_string()).unwrap_or_default()
}

const BODY: &[u8] = b"#!/bin/sh\necho pinned\n";

#[test]
fn no_seed_file_is_none() {
    let dir = fresh("none");
    checkout(&dir, &sum(BODY), None);
    assert_eq!(lsc2_build::seed_file_in(&dir, Some(TARGET)), None);
    // Nor does a host with no release target look at the pin when there is
    // no seed.
    assert_eq!(lsc2_build::seed_file_in(&dir, None), None);
    // A `.lsc-seed` folder with no `lsc` in it is none too.
    std::fs::create_dir_all(dir.join(".lsc-seed")).unwrap();
    assert_eq!(lsc2_build::seed_file_in(&dir, Some(TARGET)), None);
}

#[test]
fn the_pinned_seed_is_its_absolute_path() {
    let dir = fresh("pinned");
    checkout(&dir, &sum(BODY), Some((BODY, 0o755)));
    let got = lsc2_build::seed_file_in(&dir, Some(TARGET)).expect("the pinned seed");
    // The seeded upload's layout (`.lsc-seed`, then `lsc`).
    assert_eq!(Path::new(&got), std::path::absolute(dir.join(".lsc-seed").join("lsc")).unwrap());
    // The owner's bit alone is enough: the Mac's runner copy is 0700.
    let owner = fresh("owner-only");
    checkout(&owner, &sum(BODY), Some((BODY, 0o700)));
    assert!(lsc2_build::seed_file_in(&owner, Some(TARGET)).is_some());
}

#[test]
fn a_seed_that_is_not_the_pins_stops_the_test() {
    let dir = fresh("wrong");
    checkout(&dir, &sum(b"another release"), Some((BODY, 0o755)));
    let said = panic_of(&dir, Some(TARGET));
    assert!(said.contains(&format!("has sha256 {}", sum(BODY))), "{said}");
    assert!(
        said.contains("not the aarch64-apple-darwin sha256 release-hashes/bootstrap.pin gives"),
        "{said}"
    );
}

#[test]
fn a_seed_its_owner_cannot_run_stops_the_test() {
    let dir = fresh("mode");
    checkout(&dir, &sum(BODY), Some((BODY, 0o644)));
    let said = panic_of(&dir, Some(TARGET));
    assert!(said.contains("is there but its owner can't run it"), "{said}");
}

#[test]
fn a_link_stops_the_test() {
    let dir = fresh("link");
    checkout(&dir, &sum(BODY), None);
    let real = dir.join("real-seed");
    std::fs::write(&real, BODY).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(dir.join(".lsc-seed")).unwrap();
    std::os::unix::fs::symlink(&real, dir.join(".lsc-seed/lsc")).unwrap();
    let said = panic_of(&dir, Some(TARGET));
    assert!(said.contains("is there but is not a regular file"), "{said}");
    // A dangling link is there too.
    let dangling = fresh("dangling");
    checkout(&dangling, &sum(BODY), None);
    std::fs::create_dir_all(dangling.join(".lsc-seed")).unwrap();
    std::os::unix::fs::symlink(dangling.join("nowhere"), dangling.join(".lsc-seed/lsc")).unwrap();
    let said = panic_of(&dangling, Some(TARGET));
    assert!(said.contains("is there but is not a regular file"), "{said}");
    // A link in place of the folder, even to a good one, stops it too.
    let linked = fresh("linked-dir");
    checkout(&linked, &sum(BODY), None);
    let good = fresh("linked-target");
    checkout(&good, &sum(BODY), Some((BODY, 0o755)));
    std::os::unix::fs::symlink(good.join(".lsc-seed"), linked.join(".lsc-seed")).unwrap();
    let said = panic_of(&linked, Some(TARGET));
    assert!(said.contains("is there but is not a folder"), "{said}");
}

#[test]
fn a_file_in_place_of_the_folder_stops_the_test() {
    let dir = fresh("file-not-folder");
    checkout(&dir, &sum(BODY), None);
    std::fs::write(dir.join(".lsc-seed"), BODY).unwrap();
    std::fs::set_permissions(dir.join(".lsc-seed"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = panic_of(&dir, Some(TARGET));
    assert!(said.contains(".lsc-seed is there but is not a folder"), "{said}");
}

#[test]
fn a_pin_with_no_line_for_the_target_stops_the_test() {
    let dir = fresh("noline");
    checkout(&dir, "", Some((BODY, 0o755)));
    let said = panic_of(&dir, Some(TARGET));
    assert!(said.contains("release-hashes/bootstrap.pin gives no sha256 for aarch64-apple-darwin"), "{said}");
    let said = panic_of(&dir, None);
    assert!(said.contains("this host has no target in release-hashes/bootstrap.pin"), "{said}");
}

#[test]
fn pinned_sha256_reads_the_release_bots_pin() {
    let pin =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("release-hashes/bootstrap.pin"))
            .unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin"] {
        let got = lsc2_build::pinned_sha256(&pin, target).unwrap_or_else(|| panic!("no {target} in the pin"));
        assert_eq!(got.len(), 64, "{target}");
        assert!(pin.contains(&format!("{target} = \"{got}\"")), "{target}");
    }
    // The three lines are three different files.
    let mac = lsc2_build::pinned_sha256(&pin, "aarch64-apple-darwin").unwrap();
    assert_ne!(Some(mac), lsc2_build::pinned_sha256(&pin, "x86_64-unknown-linux-gnu"));
    assert_eq!(lsc2_build::pinned_sha256(&pin, "riscv64"), None);
    // Not lowercase hex, or not 64 of them: none.
    let upper = format!("{TARGET} = \"{}\"\n", "AB".repeat(32));
    assert_eq!(lsc2_build::pinned_sha256(&upper, TARGET), None);
    let short = format!("{TARGET} = \"{}\"\n", "ab".repeat(31));
    assert_eq!(lsc2_build::pinned_sha256(&short, TARGET), None);
    // Another target's line is not this one's, though its key ends the same.
    let other = format!("x-{TARGET} = \"{}\"\n", "ab".repeat(32));
    assert_eq!(lsc2_build::pinned_sha256(&other, TARGET), None);
    let ok = format!("{TARGET} = \"{}\"\n", "ab".repeat(32));
    assert_eq!(lsc2_build::pinned_sha256(&ok, TARGET), Some("ab".repeat(32)));
}

#[test]
fn this_hosts_target_is_a_pin_target() {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(lsc2_build::PIN_TARGET, Some("x86_64-unknown-linux-gnu"));
    }
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert_eq!(lsc2_build::PIN_TARGET, Some("aarch64-apple-darwin"));
    }
}
