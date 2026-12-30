//! The seal lsc keeps beside each record of its build and run caches that
//! it trusts for what it says (compiler/lsc/cache.lsc, `cacheSealOf`,
//! `cacheSealedText`): a symbolic link whose target is the base64url of
//! the sha256 of the record's bytes, 43 characters. A flat entry's meta
//! file `<key>.meta` is sealed by `<key>.id`; a named run-cache entry's
//! meta file `<key>.<name>.meta` and other records (the import memo, a
//! manifest, or an output's record) are sealed by `<record>.id` (so
//! `<key>.<name>.meta.id`). A record lsc did not write, or one
//! changed since, no longer matches its seal and is a miss. A test that
//! writes a record and wants lsc to take it as lsc's own, as a test of what
//! lsc does with a hit's contents does, seals it again with `reseal_meta`
//! (flat `<key>.meta`) or `reseal_record` (`<key>.<name>.meta` and other
//! records) after the write. A test file loads it with
//! `#[path = "support/cache_seal.rs"] mod cache_seal;`, beside
//! `#[path = "support/sha256.rs"] mod sha256;` and `#[path = "support/base64.rs"] mod base64;`,
//! which it uses. It has no tests of its own, as support/sha256.rs has none
//! here: each test file that loads it would run them. What checks it is lsc
//! itself: a test that seals a meta file again and then expects a hit fails
//! where the seal is wrong (sha256("") seals as
//! `47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU`).

#![allow(dead_code)]

// support/sha256.rs and support/base64.rs, which the test file loading this
// one loads too: a second `mod` of either here would load the file twice
// (clippy's `duplicate_mod`).
use crate::base64;
use crate::sha256;

use std::path::{Path, PathBuf};

/// The seal of `bytes`: the base64url, without padding, of their sha256.
pub fn seal_of(bytes: &[u8]) -> String {
    base64::encode_url_unpadded(&sha256::digest(bytes))
}

/// Where the seal of the meta file `meta` (`<key>.meta`) is: `<key>.id`.
pub fn meta_seal_path(meta: &Path) -> PathBuf {
    meta.with_extension("id")
}

/// Where the seal of the record `record` is: `<record>.id`.
pub fn record_seal_path(record: &Path) -> PathBuf {
    PathBuf::from(format!("{}.id", record.display()))
}

/// The seal at `seal` made again to hold the seal of the file at `file`'s
/// bytes now, by a new link renamed over it, as lsc writes one.
fn reseal(file: &Path, seal: &Path) {
    let bytes = std::fs::read(file).unwrap();
    let temp = PathBuf::from(format!("{}.reseal", seal.display()));
    let _ = std::fs::remove_file(&temp);
    std::os::unix::fs::symlink(seal_of(&bytes), &temp).unwrap();
    std::fs::rename(&temp, seal).unwrap();
}

/// The meta file `meta` sealed again for its bytes now.
pub fn reseal_meta(meta: &Path) {
    reseal(meta, &meta_seal_path(meta));
}

/// The record `record` sealed again for its bytes now.
pub fn reseal_record(record: &Path) {
    reseal(record, &record_seal_path(record));
}
