//! S1-08 on `--target node`: `T.parse(s, radix: r)` for each integer type,
//! `n.text(radix:, width:, fill:)` and `f.text(decimals:, width:, fill:)`
//! run the programs tests/numbers_text.rs runs natively, plainly and under
//! `tests/golden_node.rs`'s poisoned prelude, and print the same lines,
//! byte for byte: the integers through `BigInt` where a JS number does not
//! hold them, and a float's fixed decimals from its exact binary value,
//! rounded half to even, not JS's `toFixed`. `f.text()` with no labels
//! prints native's own lines for tests/float_text/sample.lsc's half a
//! million values.
//!
//! The whole file skips cleanly when `node` is not on PATH, except on CI.

mod numbers_text_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use numbers_text_common::*;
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
    let dir = std::env::temp_dir().join(format!("lsc-node-numbers-text-{name}-{}", std::process::id()));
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

/// Runs `script` with its standard output in a file, not a pipe, which
/// keeps a long output whole under the poisoned prelude.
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

/// Builds `source` natively with `lsc build --dev`, runs it with its
/// standard output in a file, and gives that output.
fn run_native(name: &str, source: &str) -> String {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    let path = dir.join("main.stdout");
    let file = std::fs::File::create(&path).unwrap();
    let out = Command::new(&exe).stdout(file).output().unwrap();
    assert!(out.status.success(), "native run of {name}: {}", text(&out.stderr));
    std::fs::read_to_string(&path).unwrap()
}

/// `got` is `want`, or the first line where they differ.
fn same_lines(what: &str, got: &str, want: &str) {
    for (index, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "{what}: line {} differs", index + 1);
    }
    assert_eq!(got.lines().count(), want.lines().count(), "{what}: the line counts differ");
    assert_eq!(got, want, "{what}");
}

#[test]
fn every_integer_type_parses_in_every_radix_on_node() {
    if !node_available() {
        return;
    }
    let (source, expected) = parse_program();
    for stdout in run_both("parse", &source) {
        same_lines("parse", &stdout, &expected);
    }
}

#[test]
fn every_integer_type_writes_in_every_radix_padded_on_node() {
    if !node_available() {
        return;
    }
    let (source, expected) = int_text_program();
    for stdout in run_both("int-text", &source) {
        same_lines("int text", &stdout, &expected);
    }
}

#[test]
fn floats_write_fixed_decimals_as_rust_does_on_node() {
    if !node_available() {
        return;
    }
    let (source, expected) = float_text_program();
    for stdout in run_both("float-text", &source) {
        same_lines("float text", &stdout, &expected);
    }
}

/// `f.text()` prints native's own text on node, byte for byte, for each of
/// tests/float_text/sample.lsc's values: random float64 and float32 bit
/// patterns, every power of two and its neighbours, integers near 2^53,
/// powers of ten and the thresholds where the text gains an exponent,
/// subnormals, exact decimal ties, and numbers a user interface shows.
/// Node's `$floatText` takes `toExponential()`'s digits for most float64
/// values and an exact search for the rest, and this holds both to native.
#[test]
fn floats_write_their_shortest_text_as_native_does_on_node() {
    if !node_available() {
        return;
    }
    let source = include_str!("float_text/sample.lsc");
    let native = run_native("float-sample-native", source);
    assert_eq!(native.lines().count(), 553_633, "the sample's size");
    for stdout in run_both("float-sample", source) {
        same_lines("float text sample", &stdout, &native);
    }
}

/// The node the tests run passes `$floatShortestOk`, compiler/lsc2/carried/jsgen-runtime.js's
/// check of `toExponential()` at load, so `$floatText` takes its fast path
/// here. A node that failed it would print the same text, only up to 45
/// times slower, which no other test would see. The checks are read from
/// the runtime's own lines, `$apply($toExponentialFn, <value>, []) ===
/// "<text>"`.
#[test]
fn node_passes_the_float_printer_check() {
    if !node_available() {
        return;
    }
    let checks: Vec<(&str, &str)> = include_str!("../compiler/lsc2/carried/jsgen-runtime.js")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("$apply($toExponentialFn, "))
        .filter_map(|rest| {
            let (value, rest) = rest.split_once(", []) === \"")?;
            Some((value, rest.split_once('"')?.0))
        })
        .collect();
    assert_eq!(checks.len(), 6, "the runtime's checks: {checks:?}");
    let script: String =
        checks.iter().map(|(value, _)| format!("console.log(({value}).toExponential());\n")).collect();
    let out = Command::new("node").arg("-e").arg(&script).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let got = text(&out.stdout);
    let want: Vec<&str> = checks.iter().map(|(_, expected)| *expected).collect();
    assert_eq!(got.lines().collect::<Vec<_>>(), want, "node's toExponential() on {checks:?}");
}

#[test]
fn labels_run_in_the_order_written_on_node() {
    if !node_available() {
        return;
    }
    for stdout in run_both("order", ORDER_PROGRAM) {
        same_lines("order", &stdout, ORDER_EXPECTED);
    }
}

/// A width past the longest String stops the program, as native's does,
/// rather than writing a short text.
#[test]
fn a_width_past_the_longest_string_stops_the_program_on_node() {
    if !node_available() {
        return;
    }
    let js = build("too-wide", "fn main():\n  print(7.text(width: 3000000000))\n");
    let out = Command::new("node").arg(&js).output().unwrap();
    assert!(!out.status.success(), "{}", text(&out.stdout));
    assert!(out.stdout.is_empty(), "{}", text(&out.stdout));
}
