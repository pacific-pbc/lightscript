//! fs.list's names in byte order (runtime/io.lsc, `sortNames`): a merge
//! sort of the names' keys, runs of 8 by insertion then merged in pairs.
//! 2,500 names of 1 to 40 bytes, many sharing long prefixes, some with
//! bytes of 0x80 and above, list in the order Rust's sort of their bytes
//! gives; so do folders of 0, 1, 2, 7, 8, 9, 16 and 17 names, at the
//! edges of the runs and merges.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const PROGRAM: &str = r#"fn main[fs, log, args]() -> null | IoError:
  for dir in args.list():
    names <= fs.list(dir)
    _ <= log.out("folder " + names!.length().text())
    for name in names!:
      _ <= log.out(name)
  null
"#;

/// `count` names from a small linear congruential generator: a prefix of
/// 0 to 3 shared stems, then 1 to 8 characters, some of them non-ASCII.
fn names(count: usize, seed: u64) -> Vec<String> {
    let stems = ["", "ps_", "ps_0123456", "record-aaaaaaaa"];
    let chars = ["a", "b", "z", "A", "0", "_", "\u{e9}", "\u{ff}", "\u{4e2d}"];
    let mut state = seed;
    let mut next = |n: u64| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) % n
    };
    let mut out = std::collections::BTreeSet::new();
    while out.len() < count {
        let mut name = stems[next(stems.len() as u64) as usize].to_string();
        for _ in 0..=next(8) {
            name.push_str(chars[next(chars.len() as u64) as usize]);
        }
        out.insert(name);
    }
    out.into_iter().collect()
}

fn folder(base: &Path, label: &str, names: &[String]) -> PathBuf {
    let dir = base.join(label);
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), "").unwrap();
    }
    dir
}

#[test]
fn names_list_in_byte_order_at_every_size() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fs_list_order-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    for (i, size) in [0usize, 1, 2, 7, 8, 9, 16, 17, 2500].iter().enumerate() {
        cases.push((format!("f{i}"), names(*size, 7 + i as u64)));
    }
    let mut cmd = Command::new(&exe);
    let mut want = Vec::new();
    for (label, list) in &cases {
        let dir = folder(&base, label, list);
        cmd.arg(&dir);
        let mut sorted = list.clone();
        sorted.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        want.push(format!("folder {}", sorted.len()));
        want.extend(sorted);
    }
    let out = cmd.output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let got: Vec<String> = stdout.lines().map(str::to_string).collect();
    assert_eq!(got.len(), want.len(), "line counts");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "line {i}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}
