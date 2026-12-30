//! fs.list on the task's worker for a small directory (runtime/io.lsc,
//! `listSmallCall`): the same checks and open as before (`listOpened`),
//! then at most two 4 KiB reads of the directory there; a directory whose
//! first read leaves no room for another entry, or that those two reads
//! do not hold whole, is rewound and read again on an I/O thread
//! (`listRestCall`). These pin that a program sees the same answers
//! either way: every listing equals Rust's `read_dir` of the folder,
//! sorted by bytes, through the whole `fs` and through `fs.read.under`,
//! for `fs.list` and `fs.listRaw`, at sizes on both sides of the worker's
//! boundary and far past it. `fs.listInfo` takes the same route, each
//! name's lstat with it: its names, kinds, sizes and inodes must equal
//! Rust's `symlink_metadata` of each entry on both routes too.
//!
//! `a_narrowed_fs_still_refuses_what_lies_outside` lists folders outside
//! the narrowing, a small one and a big one, by `..`, by an absolute path
//! and through a link to a folder outside: the whole `fs` lists each and
//! the narrowed one refuses each, as before. Were the worker's route to
//! skip the narrowing's checks, the refused ones would be listed.
//!
//! `errors_keep_their_kinds`: a missing path, a file, a folder that may not
//! be read, and a name that is not UTF-8 in a small and in a big folder
//! (an `InvalidDataError` from `fs.list`, the exact bytes from
//! `fs.listRaw`; `fs.listInfo` fails as `fs.list` does) fail as before on
//! either route.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const PROGRAM: &str = r#"fn kindOf(e: IoError) -> str:
  if e:
    | is SandboxError: "sandbox"
    | is NotFoundError: "notFound"
    | is NotDirError: "notDir"
    | is PermissionError: "permission"
    | is InvalidDataError: "invalidData"
    | else: "other"

fn listed[fs.read](path: str) -> str:
  got <= fs.list(path)
  if got is IoError: "error " + kindOf(got) + ": " + got.message else: "ok " + got.length().text() + " " + got.join("/")

fn listedRaw[fs.read](path: str) -> str:
  got <= fs.listRaw(path)
  if got is IoError:
    "error " + kindOf(got) + ": " + got.message
  else:
    "ok " + got.length().text() + " " + got.map(b => b.hex()).join("/")

fn listedInfo[fs.read](path: str) -> str:
  got <= fs.listInfo(path)
  if got is IoError:
    "error " + kindOf(got) + ": " + got.message
  else:
    "ok " + got.length().text() + " " + got.map(e => e.name + ":" + e.info.kind + ":" + e.info.size.text() + ":" + e.info.inode.text()).join("/")

fn main[fs, log, args]() -> null | IoError:
  list = args.list()
  dir = list.get(0) ?: "."
  let i = 1
  while i < list.length():
    path = list.get(i) ?: ""
    whole <= listed[fs.read](path)
    narrowed <= listed[fs.read.under(dir)](path)
    whole_raw <= listedRaw[fs.read](path)
    narrowed_raw <= listedRaw[fs.read.under(dir)](path)
    whole_info <= listedInfo[fs.read](path)
    narrowed_info <= listedInfo[fs.read.under(dir)](path)
    log(path + " | " + whole + " | " + narrowed + " | " + whole_raw + " | " + narrowed_raw + " | " + whole_info + " | " + narrowed_info)
    now i = i + 1
  null
"#;

fn build(base: &Path) -> PathBuf {
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(base)
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    exe
}

fn fresh(label: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("list_direct_{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base.canonicalize().unwrap()
}

/// A folder `dir` holding `count` empty files, each name `width` bytes
/// long or more (a prefix, then its number).
fn folder(dir: &Path, count: usize, width: usize) {
    std::fs::create_dir_all(dir).unwrap();
    for i in 0..count {
        let name = format!("{:x<width$}{i}", "n");
        std::fs::write(dir.join(name), "").unwrap();
    }
}

/// Rust's listing of `dir`: its names' bytes, sorted.
fn names(dir: &Path) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().as_bytes().to_vec()).collect();
    out.sort();
    out
}

/// The program's `fs.listInfo` line for `dir`, whose `names` are UTF-8:
/// each name with its lstat's kind, size and inode.
fn expected_info(dir: &Path, names: &[Vec<u8>]) -> String {
    use std::os::unix::fs::MetadataExt;
    let entries: Vec<String> = names
        .iter()
        .map(|n| {
            let name = text(n);
            let meta = std::fs::symlink_metadata(dir.join(&name)).unwrap();
            let t = meta.file_type();
            let kind = if t.is_symlink() {
                "link"
            } else if t.is_dir() {
                "dir"
            } else if t.is_file() {
                "file"
            } else {
                "other"
            };
            format!("{name}:{kind}:{}:{}", meta.len(), meta.ino())
        })
        .collect();
    format!("ok {} {}", names.len(), entries.join("/"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The program's two forms of a listing that succeeds with `names`.
fn expected(names: &[Vec<u8>]) -> (String, String) {
    let plain = names.iter().map(|n| text(n)).collect::<Vec<_>>().join("/");
    let raw = names.iter().map(|n| hex(n)).collect::<Vec<_>>().join("/");
    (format!("ok {} {plain}", names.len()), format!("ok {} {raw}", names.len()))
}

fn fields(stdout: &str) -> Vec<Vec<String>> {
    stdout.lines().map(|l| l.split(" | ").map(str::to_string).collect()).collect()
}

fn run(exe: &Path, cwd: &Path, narrowed: &Path, paths: &[String]) -> Vec<Vec<String>> {
    let out = Command::new(exe).current_dir(cwd).arg(narrowed).args(paths).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(
        out.status.success(),
        "{:?}: {}{}",
        out.status,
        &stdout[..stdout.len().min(4000)],
        text(&out.stderr)
    );
    let got = fields(&stdout);
    assert_eq!(got.len(), paths.len(), "one line a path");
    got
}

fn euid() -> u32 {
    let out = Command::new("id").current_dir("/").arg("-u").output().unwrap();
    text(&out.stdout).trim().parse().unwrap()
}

#[test]
fn each_size_lists_as_rust_reads_it() {
    let base = fresh("sizes");
    let exe = build(&base);
    let tree = base.join("tree");
    // The worker takes a folder whose first read is at most 3,816 bytes
    // (4 KiB less the longest entry): 117 entries of these ~10-byte names
    // (32 bytes each, with 48 for `.` and `..`), 16 of the 200-byte ones
    // (224 each); the later sizes go on to an I/O thread, 118 and 17 of
    // them after one read that held them whole.
    let cases: &[(usize, usize)] = &[
        (0, 1),
        (1, 1),
        (2, 1),
        (17, 1),
        (60, 8),
        (110, 8),
        (117, 8),
        (118, 8),
        (130, 8),
        (200, 8),
        (16, 200),
        (17, 200),
        (19, 200),
        (40, 200),
        (3000, 8),
    ];
    let mut paths = Vec::new();
    for &(count, width) in cases {
        let dir = tree.join(format!("d{count}w{width}"));
        folder(&dir, count, width);
        paths.push(dir.to_str().unwrap().to_string());
    }
    // A relative path, and a link to a folder: fs.list reads through it.
    symlink(tree.join("d130w8"), tree.join("linked")).unwrap();
    paths.push("d200w8".to_string());
    paths.push("linked".to_string());
    let got = run(&exe, &tree, &tree, &paths);
    for (path, f) in paths.iter().zip(&got) {
        let full = if path.starts_with('/') { PathBuf::from(path) } else { tree.join(path) };
        let (plain, raw) = expected(&names(&full));
        assert_eq!(&f[0], path);
        assert_eq!(f[1], plain, "{path}: the whole fs");
        assert_eq!(f[2], plain, "{path}: under the tree");
        assert_eq!(f[3], raw, "{path}: listRaw, the whole fs");
        assert_eq!(f[4], raw, "{path}: listRaw, under the tree");
        let info = expected_info(&full, &names(&full));
        assert_eq!(f[5], info, "{path}: listInfo, the whole fs");
        assert_eq!(f[6], info, "{path}: listInfo, under the tree");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_narrowed_fs_still_refuses_what_lies_outside() {
    let base = fresh("outside");
    let exe = build(&base);
    let dir = base.join("tree");
    let outside = base.join("outside");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    folder(&outside.join("small"), 5, 1);
    folder(&outside.join("big"), 1000, 8);
    symlink(&outside, dir.join("lnkout")).unwrap();
    let d = dir.to_str().unwrap();
    let o = outside.to_str().unwrap();
    let mut cases = Vec::new();
    for leaf in ["small", "big"] {
        cases.push(format!("../outside/{leaf}"));
        cases.push(format!("sub/../../outside/{leaf}"));
        cases.push(format!("{o}/{leaf}"));
        cases.push(format!("lnkout/{leaf}"));
        cases.push(format!("{d}/lnkout/{leaf}"));
    }
    cases.push(o.to_string());
    cases.push("lnkout".to_string());
    let got = run(&exe, &dir, &dir, &cases);
    for (case, f) in cases.iter().zip(&got) {
        let full = if case.starts_with('/') { PathBuf::from(case) } else { dir.join(case) };
        let (plain, raw) = expected(&names(&full));
        assert_eq!(f[1], plain, "{case}: the whole fs lists it");
        assert_eq!(f[3], raw, "{case}: the whole fs lists it raw");
        assert_eq!(f[2], "error sandbox: permission denied", "{case}: the narrowing refuses it");
        assert_eq!(f[4], "error sandbox: permission denied", "{case}: the narrowing refuses it raw");
        assert_eq!(f[5], expected_info(&full, &names(&full)), "{case}: the whole fs lists its info");
        assert_eq!(f[6], "error sandbox: permission denied", "{case}: the narrowing refuses its info");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn errors_keep_their_kinds() {
    let base = fresh("errors");
    let exe = build(&base);
    let tree = base.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("file"), "x").unwrap();
    let bad = std::ffi::OsStr::from_bytes(b"bad-\xff-name");
    for (label, count) in [("small-bad", 3), ("big-bad", 1000)] {
        folder(&tree.join(label), count, 8);
        std::fs::write(tree.join(label).join(bad), "").unwrap();
    }
    let paths: Vec<String> =
        ["missing", "file", "file/below", "small-bad", "big-bad"].iter().map(|s| s.to_string()).collect();
    let got = run(&exe, &tree, &tree, &paths);
    assert!(got[0][1].starts_with("error notFound"), "missing: {:?}", got[0]);
    assert!(got[1][1].starts_with("error notDir"), "file: {:?}", got[1]);
    assert!(
        got[2][1].starts_with("error notDir") || got[2][1].starts_with("error notFound"),
        "file/below: {:?}",
        got[2]
    );
    for f in &got[..3] {
        // The narrowing gives the same error for a path inside it.
        assert_eq!(f[1], f[2], "{f:?}");
        assert_eq!(f[1], f[3], "{f:?}");
        assert_eq!(f[3], f[4], "{f:?}");
        assert_eq!(f[1], f[5], "{f:?}");
        assert_eq!(f[5], f[6], "{f:?}");
    }
    for (i, label) in [(3, "small-bad"), (4, "big-bad")] {
        let f = &got[i];
        assert!(f[1].starts_with("error invalidData: "), "{label}: {f:?}");
        assert_eq!(f[1], f[2], "{label}: {f:?}");
        let (_, raw) = expected(&names(&tree.join(label)));
        assert_eq!(f[3], raw, "{label}: listRaw keeps the exact bytes");
        assert_eq!(f[4], raw, "{label}: listRaw under the tree");
        assert_eq!(f[5], f[1], "{label}: listInfo fails as fs.list does");
        assert_eq!(f[6], f[1], "{label}: listInfo under the tree");
    }
    // A folder this user may not read, unless it is root, who may.
    if euid() != 0 {
        let shut = tree.join("shut");
        folder(&shut, 3, 1);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o300)).unwrap();
        let got = run(&exe, &tree, &tree, &["shut".to_string()]);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(got[0][1].starts_with("error permission"), "shut: {:?}", got[0]);
        assert_eq!(got[0][1], got[0][2], "{:?}", got[0]);
        assert_eq!(got[0][1], got[0][5], "{:?}", got[0]);
        assert_eq!(got[0][5], got[0][6], "{:?}", got[0]);
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// Names that share their first bytes, or differ only past the eighth, or
/// in a byte of 128 or more, so the sort's key (each name's first 8 bytes
/// as one word, runtime/io.lsc's `nameKey`) ties, or decides by a high
/// byte, or by a name that ends inside it: every listing, through both
/// routes and for `fs.list`, `fs.listRaw` and `fs.listInfo`, must still be
/// Rust's byte order. Folders of 2 to 17 names cross the sort's runs of 8,
/// and the random ones of 600 and 3,000 merge through many levels.
#[test]
fn names_sharing_their_first_bytes_sort_by_bytes() {
    let base = fresh("keys");
    let exe = build(&base);
    let tree = base.join("tree");
    let mut paths = Vec::new();
    let mut add = |label: &str, names: &[String]| {
        let dir = tree.join(label);
        std::fs::create_dir_all(&dir).unwrap();
        for n in names {
            std::fs::write(dir.join(n), "").unwrap();
        }
        paths.push(dir.to_str().unwrap().to_string());
    };
    // Prefixes of one another, around the eighth byte.
    let edges: Vec<String> = [
        "a",
        "ab",
        "abcdefg",
        "abcdefgh",
        "abcdefgh0",
        "abcdefghA",
        "abcdefgi",
        "abcdefg0",
        "abcdefgh00",
        "abcdefghz",
        "abcdefgg",
        "abcdefgé",
        "abcdefghé",
        "é",
        "éa",
        "z",
        "zzzzzzzz",
        "zzzzzzzzz",
        "ÿ",
        "日本",
        "abcdefgh~",
        "abcdefgh\u{7f}",
        "B",
        "_",
        "abcdefghabcdefgh1",
        "abcdefghabcdefgh",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for count in [2, 3, 7, 8, 9, 15, 16, 17] {
        add(&format!("edges{count}"), &edges[..count]);
    }
    add("edges", &edges);
    // Random names over a small alphabet, 1 to 14 characters, written in sorted
    // order so they reach the sort in the filesystem's order; many keys tie and
    // many names are prefixes of others.
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let alphabet = ["a", "b", "é", "0"];
    for (label, count) in [("shuffled600", 600usize), ("shuffled3000", 3000)] {
        let mut set = std::collections::BTreeSet::new();
        while set.len() < count {
            let len = 1 + next(14) as usize;
            let name: String = (0..len).map(|_| alphabet[next(4) as usize]).collect();
            set.insert(name);
        }
        let names: Vec<String> = set.into_iter().collect();
        add(label, &names);
    }
    let got = run(&exe, &tree, &tree, &paths);
    for (path, f) in paths.iter().zip(&got) {
        let full = PathBuf::from(path);
        let (plain, raw) = expected(&names(&full));
        assert_eq!(&f[0], path);
        assert_eq!(f[1], plain, "{path}: the whole fs");
        assert_eq!(f[2], plain, "{path}: under the tree");
        assert_eq!(f[3], raw, "{path}: listRaw, the whole fs");
        assert_eq!(f[4], raw, "{path}: listRaw, under the tree");
        let info = expected_info(&full, &names(&full));
        assert_eq!(f[5], info, "{path}: listInfo, the whole fs");
        assert_eq!(f[6], info, "{path}: listInfo, under the tree");
    }
    std::fs::remove_dir_all(&base).unwrap();
}
