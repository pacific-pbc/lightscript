//! S1-09 on `--target node`: `random.int` with bounds known only at run
//! time, `random.bytes(n)`, `random.token(bytes: n)`, `random.hex(bytes: n)`
//! and `a.equalSecret(b)` run the programs tests/random_secret.rs runs
//! natively, plainly and under `tests/golden_node.rs`'s poisoned prelude,
//! and encode the same bytes as native does, bit for bit.
//!
//! The whole file skips cleanly when `node` is not on PATH, except on CI.

mod random_secret_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use random_secret_common::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping: node is not installed");
    }
    found
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-node-random-secret-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as `tests/clock_mono.rs` does.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

/// Builds `source` with `lsc build --dev --target node --main`.
fn build(name: &str, source: &str) -> PathBuf {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let js = dir.join("main.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        js.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build of {name}: {}", text(&out.stderr));
    js
}

/// Runs `script` with its standard output in a file, not a pipe: under
/// the poisoned prelude, a `print` that fills a pipe loses the rest of its
/// output (a 131,072-byte line to `| wc -c` does, with no `random` call), so
/// the 65,536-byte draws are read back from the file.
fn run(script: &Path) -> String {
    let path = script.with_extension("stdout");
    let file = std::fs::File::create(&path).unwrap();
    let out = Command::new("node").arg(script).stdout(file).output().unwrap();
    assert!(out.status.success(), "{}: {}", script.display(), text(&out.stderr));
    std::fs::read_to_string(&path).unwrap()
}

/// Builds `source` for node and gives its standard output, plain and under
/// the poisoned prelude.
fn run_both(name: &str, source: &str) -> [String; 2] {
    let js = build(name, source);
    [run(&js), run(&poisoned(&js))]
}

#[test]
fn bytes_hex_and_tokens_have_their_lengths_and_alphabets_on_node() {
    if !node_available() {
        return;
    }
    for stdout in run_both("sizes", &sizes_program()) {
        check_sizes(&stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        let last = 3 * (SIZES.len() - 1);
        check_spread(lines[last]);
        check_spread(lines[last + 1]);
        check_spread(&hex_of(&decode_token(lines[last + 2]).unwrap()));
    }
}

#[test]
fn random_int_takes_bounds_known_only_at_run_time_on_node() {
    if !node_available() {
        return;
    }
    for stdout in run_both("bounds", BOUNDS_PROGRAM) {
        check_bounds(&stdout);
    }
}

#[test]
fn equal_secret_compares_every_byte_on_node() {
    if !node_available() {
        return;
    }
    for stdout in run_both("equal", EQUAL_PROGRAM) {
        assert_eq!(stdout, EQUAL_EXPECTED);
    }
}

/// The encodings, from bytes the test chooses, as tests/random_secret.rs
/// checks them natively: the module's `randomFillSync` is replaced by one
/// that writes 0, 1, 2, ... into its buffer. Native prints the same lines
/// from the same bytes, so the two targets encode alike.
#[test]
fn hex_and_tokens_encode_the_drawn_bytes_as_native_does_on_node() {
    if !node_available() {
        return;
    }
    let js = build("counting", &counting_program());
    let module = std::fs::read_to_string(&js).unwrap();
    let import = "import { randomFillSync as $randomFillSyncImport } from \"node:crypto\";";
    assert!(module.contains(import), "the module imports randomFillSync from node:crypto");
    let stub = "function $randomFillSyncImport(view) {\n  for (let i = 0; i < view.byteLength; i++) view.setUint8(i, i & 255);\n  return view;\n}";
    let counting = js.with_extension("counting.mjs");
    std::fs::write(&counting, module.replace(import, stub)).unwrap();
    assert_eq!(run(&counting), counting_expected());
}

/// A library build compares secrets too: `equalSecret` needs no capability,
/// so a library carries it. Its `random` operations draw from the captured
/// `crypto.getRandomValues` (frontend M3; docs/j1-js-backend.md,
/// "Capabilities across a library export"): the library imports nothing
/// from node:crypto and never names node's `randomFillSync`.
#[test]
fn a_library_compares_secrets_on_node() {
    let dir = fresh("library");
    let src = dir.join("lib.lsc");
    std::fs::write(
        &src,
        "pub fn same(a: str, b: str) -> bool:\n  a.bytes().equalSecret(b.bytes())\n\n\
         fn main[random, log]() -> null | IoError:\n  t <= random.token(bytes: 32)!\n  _ <= log.out(t)\n  h <= random.hex(bytes: 16)!\n  _ <= log.out(h)\n  b <= random.bytes(4)!\n  _ <= log.out(b.length())\n  null\n",
    )
    .unwrap();
    let js = dir.join("lib.mjs");
    let out = lsc(&["build", "--target", "node", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "library build: {}", text(&out.stderr));
    let module = std::fs::read_to_string(&js).unwrap();
    for name in ["node:crypto", "randomFillSync"] {
        assert!(!module.contains(name), "a library build contains {name}");
    }
    if !node_available() {
        return;
    }
    let harness = dir.join("harness.mjs");
    std::fs::write(
        &harness,
        "import { same } from \"./lib.mjs\";\nconsole.log(same(\"key\", \"key\"), same(\"key\", \"kez\"), same(\"key\", \"keys\"));\n",
    )
    .unwrap();
    assert_eq!(run(&harness), "true false false\n");
}
