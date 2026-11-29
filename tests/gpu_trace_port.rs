//! The LightScript ports of `tools/gpu-trace/intervals.pl`, `frames.pl` and
//! `frame-state.pl` (`tools/gpu-trace/*.lsc`) print what the perl scripts
//! printed for small synthetic inputs in `tests/gpu_trace_ports/`: an
//! xctrace metal-gpu-intervals export, two interval lists and a
//! gpu-performance-state export. Each `.expected` file there is the perl
//! script's standard output for the same input, taken on the Mac mini on
//! Oct 8 2026, before the perl scripts were removed. The inputs hold the
//! cases the scripts treat specially: `ref` fields, a `ref` to an id no row
//! defines, missing fields, another process, equal starts, a command buffer
//! that comes back after its frame, a part frame at the end, a frame no
//! state covers, and `%.1f` ties such as 1.25, 1.35, 0.15 and 0.35 ms.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/gpu_trace_ports").join(name)
}

fn expected(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).unwrap()
}

// Runs `tools/gpu-trace/<tool>.lsc` as a script, with `args` and, if
// given, a fixture on standard input.
fn run(tool: &str, args: &[&Path], stdin: Option<&str>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.arg("run").arg(root().join("tools/gpu-trace").join(format!("{tool}.lsc"))).args(args);
    if let Some(name) = stdin {
        command.stdin(File::open(fixture(name)).unwrap());
    }
    command.output().unwrap()
}

fn check(out: Output, want: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected(want));
    assert_eq!(stderr, "");
}

#[test]
fn intervals_prints_what_intervals_pl_printed() {
    check(run("intervals", &[Path::new("plane_sweep")], Some("intervals.xml")), "intervals.expected");
}

#[test]
fn frames_prints_what_frames_pl_printed() {
    check(run("frames", &[], Some("frames.txt")), "frames.expected");
}

#[test]
fn frames_with_no_frame_after_the_warm_up_prints_zeros() {
    check(run("frames", &[], Some("frames-short.txt")), "frames-short.expected");
}

#[test]
fn frame_state_prints_what_frame_state_pl_printed() {
    let intervals = fixture("frames.txt");
    let states = fixture("perf.xml");
    check(run("frame-state", &[&intervals, &states], None), "frame-state.expected");
}

#[test]
fn frame_state_with_a_missing_file_fails_with_status_2() {
    let missing = fixture("no-such-file.txt");
    let states = fixture("perf.xml");
    let out = run("frame-state", &[&missing, &states], None);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("frame-state: {}: not found\n", missing.display())
    );
}
