//! lsc2's memory layout of each type (`compiler/lsc2/layout.lsc`; N9), which the Rust lsc's had to match (its `layout` was
//! LLVM's natural layout of the IR type `llvm_type` gave). The runtime's
//! files read values through `Addr` offsets, so the layout must not move
//! under them.
//!
//! `lsc2 --layout tests/compiler_lsc2/layout.lsc` prints, for each struct
//! of the probe, its size, its alignment and each field's offset. Each
//! expected line below follows from `layout`'s rules, and clang 18 gives
//! the same numbers for the LLVM types (checked on Oct 11 with
//! `ptrtoint (getelementptr ...)` constants, x86_64 data layout).

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::PathBuf;
use std::process::{Command, Output};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-layout")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn succeeded(what: &str, output: &Output) -> String {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// The probe's own structs, as `<name> <size> <align> <offset>...`.
#[test]
fn each_type_is_laid_out_as_the_rust_lsc_lays_it_out() {
    let output = Command::new(lsc2())
        .current_dir(root())
        .args(["--layout", "tests/compiler_lsc2/layout.lsc"])
        .checked_output();
    let printed = succeeded("lsc2 --layout", &output);
    let probe = ["Ints", "Wide", "Scalars", "Sequences", "Composites", "Handles", "WideUnion"];
    let lines: Vec<&str> =
        printed.lines().filter(|line| probe.contains(&line.split(' ').next().unwrap_or(""))).collect();
    assert_eq!(
        lines,
        [
            // Each integer on its own size.
            "Ints 24 8 0 2 4 8 16",
            // int128 is 16 bytes on 16.
            "Wide 48 16 0 16 32",
            // bool is 1 byte; float32 4; float64 8.
            "Scalars 16 8 0 4 8",
            // String, Bytes and List are { ptr, i64 }; Map is a ptr.
            "Sequences 56 8 0 16 32 48",
            // (int8, int32) is 8 on 4; `int | String | null` a tag and 2
            // words, 24; `bool | null` a tag and 1 word, 16; null takes no
            // bytes; Pair<int8, int64> 16 on 8; Ints 24.
            "Composites 96 8 0 4 16 40 56 56 72",
            // A Channel is a ptr.
            "Handles 16 8 0 8",
            // `Wide | String` is a tag and 6 words, 56, on 8, though Wide
            // is on 16: its payload is at 8, as LLVM's `{ i8, [6 x i64] }`
            // has it. Wide after it is on 16 again.
            "WideUnion 112 16 0 8 64",
        ]
    );
}

/// A probe that does not parse is reported as `lsc2` reports any error.
#[test]
fn a_probe_that_does_not_parse_is_an_error() {
    let directory = scratch("bad");
    let source = directory.join("bad.lsc");
    std::fs::write(&source, "struct Bad:\n  a int\n").unwrap();
    let output = Command::new(lsc2()).arg("--layout").arg(&source).checked_output();
    assert!(!output.status.success(), "lsc2 --layout accepted a bad probe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("bad.lsc:2:"), "expected the error's place in:\n{stderr}");
}
