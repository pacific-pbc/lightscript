//! `lsc2 update` and `lsc2 pin upgrade` (compiler/lsc2/update.lsc and
//! pin.lsc) pass the Rust lsc's own tests of `lsc update` and `lsc pin
//! upgrade`: tests/lsc_update.rs and tests/lsc_pin_upgrade.rs, run again
//! here with lsc2 (tests/support/lsc2.rs) as the lsc under test, against
//! the same fake forge and the same fake releases (tests/lsc_update/forge.rs).
//!
//! lsc2 is the binary the release assets carry from R-day, so it reads and
//! writes the install root, the manifests and the pins as the Rust lsc does.
//! Two tests still read the file `LSC_TEST_COMPILER` names where they
//! name `lsc_test_compiler::path()` themselves: lsc's top-level `--help`,
//! and a real release built from that lsc, which `lsc2 update` installs
//! and smoke-tests.
//!
//! lsc2's update runs curl, so lsc2 is a scheduled program, which lsc2
//! builds only for Linux so far: these run on Linux.
#![cfg(target_os = "linux")]
// Each suite loads tests/lsc_update/forge.rs as its own `forge`, as it does
// in its own test crate, so that file is a module twice here.
#![allow(clippy::duplicate_mod)]

use std::path::PathBuf;
use std::process::Command;

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/lsc2.rs"]
mod shared_lsc2;
#[path = "support/str_spelling.rs"]
mod str_spelling;

use str_spelling::find_head;

/// The lsc these tests run (tests/lsc_update/forge.rs, `tool`): lsc2.
fn lsc_under_test() -> PathBuf {
    shared_lsc2::lsc2().to_path_buf()
}

#[path = "lsc_update.rs"]
mod update;

#[path = "lsc_pin_upgrade.rs"]
mod pin_upgrade;

/// lsc2 carries the release keys of compiler/lsc2/release-keys, the list
/// the release bot reads at a commit: the same key lines, in the same
/// order, in `updateReleaseKeys` (compiler/lsc2/update.lsc).
#[test]
fn lsc2_carries_the_release_keys() {
    assert_same_lines("compiler/lsc2/release-keys", "updateReleaseKeys");
}

/// lsc2 refuses the keys of compiler/lsc2/revoked-keys: the same
/// fingerprint lines, in the same order, in `updateRevokedKeys`.
#[test]
fn lsc2_carries_the_revoked_keys() {
    assert_same_lines("compiler/lsc2/revoked-keys", "updateRevokedKeys");
}

/// The key lists have one place, so no second list can disagree with the
/// one lsc2 carries and the release bot reads: the Rust lsc's
/// src/update/release-keys and revoked-keys are gone.
#[test]
fn the_key_lists_have_one_place() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for gone in ["src/update/release-keys", "src/update/revoked-keys"] {
        assert!(!root.join(gone).exists(), "{gone} is a second key list");
    }
}

/// Signed release manifests:
/// compiler/lsc2/release-keys and lsc2's copy each list exactly the
/// release bot's KMS key, the recovery key and the release bot's key for
/// public releases (update::RELEASE_KEYS), in that order, and
/// `ssh-keygen -l` gives each key the fingerprint the keys' own receipt
/// gives. The revoked list stays empty.
#[test]
fn the_release_keys_are_the_kms_release_and_recovery_keys() {
    let want: Vec<String> =
        update::RELEASE_KEYS.iter().map(|(name, public, _)| format!("{name} {public}")).collect();
    assert_eq!(file_lines("compiler/lsc2/release-keys"), want, "compiler/lsc2/release-keys");
    assert_eq!(literal_lines("updateReleaseKeys"), want, "updateReleaseKeys");
    let dir = std::env::temp_dir().join(format!("lsc2-release-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (n, line) in literal_lines("updateReleaseKeys").iter().enumerate() {
        let (name, public, fingerprint) = update::RELEASE_KEYS[n];
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words.len(), 3, "{line}");
        assert_eq!(words[0], name, "{line}");
        assert_eq!(format!("{} {}", words[1], words[2]), public, "{line}");
        let file = dir.join(format!("{name}.pub"));
        std::fs::write(&file, format!("{} {} {name}\n", words[1], words[2])).unwrap();
        let out = Command::new("/usr/bin/ssh-keygen").args(["-l", "-f"]).arg(&file).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let printed = String::from_utf8(out.stdout).unwrap();
        let words: Vec<&str> = printed.split_whitespace().collect();
        assert_eq!(words.first(), Some(&"256"), "{name} is not a 256-bit key: {printed}");
        assert_eq!(words.get(1), Some(&fingerprint), "{name}'s fingerprint: {printed}");
        assert_eq!(words.last(), Some(&"(ED25519)"), "{name} is not Ed25519: {printed}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    let revoked = file_lines("compiler/lsc2/revoked-keys");
    assert!(revoked.is_empty(), "compiler/lsc2/revoked-keys lists a key");
    assert!(literal_lines("updateRevokedKeys").is_empty(), "updateRevokedKeys lists a key");
}

/// The lines of `file` other than `#` lines and blank ones are those of the
/// one string literal that compiler/lsc2/update.lsc's `function` gives.
fn assert_same_lines(file: &str, function: &str) {
    assert_eq!(file_lines(file), literal_lines(function), "{file} and {function} differ");
}

/// The lines of the repository's `file` other than `#` lines and blank ones.
fn file_lines(file: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let lines = text.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    lines.map(str::to_string).collect()
}

/// The lines of the one string literal that compiler/lsc2/update.lsc's
/// `function` gives, blank ones left out.
fn literal_lines(function: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let lsc2 = std::fs::read_to_string(root.join("compiler/lsc2/update.lsc")).unwrap();
    // Its head spells the string type `str`.
    let body = find_head(&lsc2, &format!("fn {function}() -> str:\n"))
        .and_then(|(_, end)| lsc2[end..].lines().next())
        .unwrap_or_else(|| panic!("compiler/lsc2/update.lsc has no `fn {function}() -> str:`"));
    let literal = body.trim().strip_prefix('"').and_then(|b| b.strip_suffix('"'));
    let literal = literal.unwrap_or_else(|| panic!("{function}'s body is one string literal"));
    literal.split("\\n").filter(|line| !line.is_empty()).map(str::to_string).collect()
}
