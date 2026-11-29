//! An old release in a registry with a log, for the tests of the 3-day
//! release age (tests/add_update.rs, P6), with no call
//! into pkg/'s crate. No command and no environment variable sets a
//! release's time: `lsc pkg publish` stamps it with the writer's clock.
//!
//! So `publish_aged` runs the real `lsc pkg publish` in a copy of the
//! registry, with a cache of its own, and moves what it wrote into the
//! registry: the release's folder and its archive, which carry no time, and
//! its log entry, whose last line, `published <seconds>`, it moves back by
//! the age. It appends that entry to the registry's log as pkg/src/log.rs
//! writes one (`prepare`, `commit`): RFC 6962 leaf and node hashes, the
//! C2SP tlog-tiles layout of level-0 hash tiles and entry bundles, and a
//! checkpoint signed by the log key with `ssh-keygen -Y sign -n
//! lightscript-log` (pkg/src/registry.rs, `append_signed`). The registry's
//! log is only ever appended to, so a checkpoint any reader saw before
//! stays consistent with it.
//!
//! Times never go down along the log (pkg/src/registry.rs,
//! `append_release_at`, which lifts a writer's clock that reads a little
//! behind to the log's newest time). Here a stamp below the newest release
//! time in the log fails the test rather than give the release a wrong
//! age, so publish the oldest first.
//!
//! `lsc pkg publish` resolves a package's registry dependencies first, so
//! an old release that requires a younger one, which the registry lacks
//! yet, cannot be published there. The caller names such a dependency's
//! package folder, and it is published first, to the copy alone.
//!
//! A test file loads it with `#[path = "support/pkg_aged.rs"] mod
//! pkg_aged;` beside `mod lsc_test_compiler`, whose `lsc` it publishes
//! with, and `mod sha256` (support/sha256.rs). The test file names
//! sha256.rs itself, so our CI picks the test when that file changes.

#![allow(dead_code)]

use super::sha256;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The width of a full tile (pkg/src/log.rs, `TILE`).
const TILE: usize = 256;

/// A registry with a log, and the keys that write to it.
pub struct Registry<'a> {
    /// The folder `lsc` runs in; the paths below are relative to it.
    pub root: &'a Path,
    /// The registry's folder.
    pub dir: &'a str,
    /// The log key's private key, which signs each checkpoint.
    pub log_key: &'a str,
    /// The owner's private key, which signs each release.
    pub sign: &'a str,
}

/// Publishes the package in the folder `package` with `lsc pkg publish`,
/// stamped `age` seconds before the time that publish gave it, which must
/// not be below the newest release time in the log. `first` are the
/// package folders of registry dependencies the registry lacks yet: each is
/// published, in order, to the copy the publish runs in, and never reaches
/// the registry.
pub fn publish_aged(registry: &Registry, package: &str, first: &[String], age: u64) {
    let real = registry.root.join(registry.dir);
    let scratch = registry.root.join(format!("{}.aged", registry.dir));
    let _ = fs::remove_dir_all(&scratch);
    let copy = scratch.join("registry");
    copy_tree(&real, &copy);
    for dir in first.iter().map(String::as_str).chain([package]) {
        publish(registry, &copy, &scratch.join("cache"), dir);
    }
    let (_, size) = checkpoint(&copy.join("log"));
    let entry = String::from_utf8(entries(&copy.join("log"), size).pop().unwrap()).unwrap();
    let field = |key: &str| {
        entry.lines().find_map(|l| l.strip_prefix(key)).unwrap_or_else(|| panic!("no `{key}` in:\n{entry}"))
    };
    let (name, version, tree) = (field("name "), field("version "), field("tree "));
    // What the publish wrote besides the log (pkg/src/store.rs, `publish`).
    copy_tree(&copy.join(name).join(version), &real.join(name).join(version));
    let archive = Path::new("archives").join(tree.strip_prefix("sha256:").unwrap());
    fs::create_dir_all(real.join("archives")).unwrap();
    fs::copy(copy.join(&archive), real.join(&archive)).unwrap();
    let stamped = published(entry.as_bytes()).unwrap_or_else(|| panic!("no `published` time in:\n{entry}"));
    let unstamped = entry.strip_suffix(&format!("published {stamped}\n")).unwrap();
    let log = real.join("log");
    let (_, size) = checkpoint(&log);
    let newest = entries(&log, size).iter().filter_map(|e| published(e)).max().unwrap_or(0);
    let time = stamped.saturating_sub(age);
    assert!(
        time >= newest,
        "`{name}` {version} would be stamped {time}, before the log's newest release time, {newest}: publish the oldest first"
    );
    append(&log, &registry.root.join(registry.log_key), format!("{unstamped}published {time}\n").as_bytes());
    fs::remove_dir_all(&scratch).unwrap();
}

/// `lsc pkg publish` of the package in `package` to `to`, with the cache
/// `cache`, so the copy's checkpoints never reach the caller's cache. Like
/// tests/add_update.rs's `lsc`, it reaches no network: a curl to any
/// https URL fails at once on a closed port.
fn publish(registry: &Registry, to: &Path, cache: &Path, package: &str) {
    let output = Command::new(super::lsc_test_compiler::path())
        .current_dir(registry.root)
        .env("LSC_CACHE", cache)
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env_remove("no_proxy")
        .env_remove("NO_PROXY")
        .args(["pkg", "publish", "--registry"])
        .arg(to)
        .args(["--log-key", registry.log_key, "--sign", registry.sign, package])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "lsc pkg publish {package}:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A release entry's time: its last line, `published <seconds>`
/// (pkg/src/registry.rs, `encode`). Other entries have none.
fn published(entry: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(entry).ok()?;
    if !text.starts_with("lightscript-release v1\n") {
        return None;
    }
    text.lines().last()?.strip_prefix("published ")?.parse().ok()
}

/// The origin and size of the log in `log`, from its checkpoint file: the
/// checkpoint's three lines (origin, size, root), a blank line, and the
/// armored SSHSIG (pkg/src/log.rs, `split_signed`).
fn checkpoint(log: &Path) -> (String, usize) {
    let text = fs::read_to_string(log.join("checkpoint")).unwrap();
    let (body, _) = text.split_once("\n\n").unwrap();
    let lines: Vec<&str> = body.lines().collect();
    let [origin, size, _] = lines.as_slice() else { panic!("not a checkpoint:\n{text}") };
    (origin.to_string(), size.parse().unwrap())
}

/// The log's first `size` entries, in order, from its entry bundles: each
/// entry as its length in two bytes, big-endian, then its bytes
/// (pkg/src/log.rs, `entries`).
fn entries(log: &Path, size: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut index = 0;
    while out.len() < size {
        let width = (size - index * TILE).min(TILE);
        let path = log.join(tile_path("entries", index, width));
        let bytes = fs::read(&path).unwrap();
        let mut at = 0;
        for _ in 0..width {
            let len = usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]));
            out.push(bytes[at + 2..at + 2 + len].to_vec());
            at += 2 + len;
        }
        assert_eq!(at, bytes.len(), "`{}` has bytes after its entries", path.display());
        index += 1;
    }
    out
}

/// Appends `entry` to the log in `log`, as pkg/src/log.rs's `prepare` and
/// `commit` do: the last tile of each kind at its new width (earlier full
/// tiles stay, and so does each narrower partial tile, which a reader of an
/// older checkpoint reads), then the checkpoint, signed with `log_key`.
fn append(log: &Path, log_key: &Path, entry: &[u8]) {
    let (origin, size) = checkpoint(log);
    let mut entries = entries(log, size);
    entries.push(entry.to_vec());
    let hashes: Vec<[u8; 32]> = entries.iter().map(|e| leaf_hash(e)).collect();
    let tile = size / TILE;
    let start = tile * TILE;
    let width = entries.len() - start;
    let mut bundle = Vec::new();
    for e in &entries[start..] {
        bundle.extend_from_slice(&u16::try_from(e.len()).unwrap().to_be_bytes());
        bundle.extend_from_slice(e);
    }
    write(&log.join(tile_path("entries", tile, width)), &bundle);
    write(&log.join(tile_path("0", tile, width)), &hashes[start..].concat());
    let text = format!("{origin}\n{}\n{}\n", entries.len(), sha256::hex(&root(&hashes)));
    let signature = sign(log_key, "lightscript-log", text.as_bytes());
    write(&log.join("checkpoint"), format!("{text}\n{signature}").as_bytes());
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// RFC 6962's leaf hash: SHA-256 of 0x00 and the entry.
fn leaf_hash(entry: &[u8]) -> [u8; 32] {
    let mut h = sha256::Sha256::new();
    h.update(&[0]);
    h.update(entry);
    h.finish()
}

/// RFC 6962's node hash: SHA-256 of 0x01 and the two children.
fn node_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut h = sha256::Sha256::new();
    h.update(&[1]);
    h.update(left);
    h.update(right);
    h.finish()
}

/// The RFC 6962 root of `leaves`: the empty tree hashes as SHA-256 of
/// nothing; otherwise split at the largest power of two below the size
/// (pkg/src/log.rs, `root`).
fn root(leaves: &[[u8; 32]]) -> [u8; 32] {
    match leaves.len() {
        0 => sha256::digest(b""),
        1 => leaves[0],
        n => {
            let mut k = 1;
            while k * 2 < n {
                k *= 2;
            }
            node_hash(&root(&leaves[..k]), &root(&leaves[k..]))
        }
    }
}

/// A tile's path in the C2SP encoding, `tile/0/x001/234`, with `.p/<width>`
/// for a partial tile (pkg/src/log.rs, `tile_path`).
fn tile_path(level: &str, index: usize, width: usize) -> String {
    let digits = index.to_string();
    let padded = format!("{digits:0>w$}", w = digits.len().div_ceil(3) * 3);
    let groups: Vec<&str> = padded.as_bytes().chunks(3).map(|c| std::str::from_utf8(c).unwrap()).collect();
    let (last, rest) = groups.split_last().unwrap();
    let mut path = format!("tile/{level}/");
    for group in rest {
        path.push_str(&format!("x{group}/"));
    }
    path.push_str(last);
    if width < TILE {
        path.push_str(&format!(".p/{width}"));
    }
    path
}

/// The armored SSHSIG of `data` by the private key in `key`, in
/// `namespace`, the data on stdin and the signature on stdout
/// (pkg/src/sign.rs, `sign`).
fn sign(key: &Path, namespace: &str, data: &[u8]) -> String {
    let mut child = Command::new("ssh-keygen")
        .args(["-q", "-Y", "sign", "-n", namespace, "-f"])
        .arg(key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "ssh-keygen -Y sign: {}", String::from_utf8_lossy(&out.stderr));
    let signature = String::from_utf8(out.stdout).unwrap();
    assert!(signature.starts_with("-----BEGIN SSH SIGNATURE-----"), "{signature}");
    signature
}

#[cfg(test)]
mod tests {
    use super::*;

    /// pkg/src/log.rs's own cases (`rfc6962_roots`, `tile_paths`).
    #[test]
    fn roots_and_tile_paths_are_pkg_logs() {
        assert_eq!(
            sha256::hex(&root(&[])),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let l: Vec<[u8; 32]> = (0..3u8).map(|i| leaf_hash(&[i])).collect();
        assert_eq!(root(&l[..1]), l[0]);
        assert_eq!(root(&l[..2]), node_hash(&l[0], &l[1]));
        assert_eq!(root(&l), node_hash(&node_hash(&l[0], &l[1]), &l[2]));
        assert_eq!(
            sha256::hex(&leaf_hash(b"")),
            "6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d"
        );
        assert_eq!(tile_path("0", 0, 256), "tile/0/000");
        assert_eq!(tile_path("0", 1234067, 256), "tile/0/x001/x234/067");
        assert_eq!(tile_path("entries", 3, 17), "tile/entries/003.p/17");
    }
}
