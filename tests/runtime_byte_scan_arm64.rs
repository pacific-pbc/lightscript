//! The arm64 `byteScan` of runtime/strings.lsc, run before merge: tests/programs/split-byte-chunks.lsc, built for
//! arm64 Linux, run where this host can run arm64 code, and checked
//! against the program's own `// expect:` lines. Our CI's hosts are x86_64
//! Linux, so tests/golden.rs runs that program only through the x86_64
//! scan; this file runs the NEON one.
//!
//! Where it runs the arm64 build:
//! - with `LSC_QEMU_AARCH64_RUNS` set (the host has `qemu-aarch64` on
//!   PATH, as our CI's hosts do (a qemu/bin folder in the CI's home), no binfmt_misc
//!   entry), through `qemu-aarch64` or `qemu-aarch64-static` on PATH
//!   alone, and a host with neither fails;
//! - else directly, where the kernel runs it (an arm64 host, or qemu-user
//!   registered through binfmt_misc, as on a build host and the PR
//!   hosts), then through qemu on PATH; where neither runs it, the test
//!   is skipped with a line saying so, unless `LSC_ARM64_RUNS` (the host
//!   runs arm64 code, as the other arm64 tests read it) makes that a
//!   failure.
//!
//! So a host that loses its qemu doesn't quietly stop checking the scan.
//!
//! affected selection: a change to runtime/ runs every binary named after
//! the runtime (this one is `runtime_*`); a change to the program runs
//! the binaries that name it, as this one does below; lsc2's arm64
//! codegen needs the full suite. Our CI pins the first two.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The program, from the repository's top.
const PROGRAM: &str = "tests/programs/split-byte-chunks.lsc";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The program's `// expect:` lines, in order.
fn expected(source: &str) -> Vec<String> {
    source.lines().filter_map(|line| line.strip_prefix("// expect: ")).map(str::to_string).collect()
}

/// The program built for arm64 Linux in a fresh folder: the executable.
fn built_arm64() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runtime_byte_scan_arm64");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(PROGRAM);
    std::fs::copy(&source, dir.join("main.lsc")).unwrap();
    let output = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "arm64-linux", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "lsc build --target arm64-linux {PROGRAM}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    );
    dir.join("main")
}

/// How the arm64 build ran, and what it gave; null where nothing here
/// runs it (the kernel refuses it, ENOEXEC, and no qemu is on PATH).
fn run_arm64(program: &Path) -> Option<(String, Output)> {
    if std::env::var_os("LSC_QEMU_AARCH64_RUNS").is_none() {
        match Command::new(program).output() {
            Ok(output) => return Some(("directly".to_string(), output)),
            Err(error) if error.raw_os_error() == Some(8) => {}
            Err(error) => panic!("{}: {error}", program.display()),
        }
    }
    for qemu in ["qemu-aarch64", "qemu-aarch64-static"] {
        match Command::new(qemu).arg(program).output() {
            Ok(output) => return Some((qemu.to_string(), output)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("{qemu} {}: {error}", program.display()),
        }
    }
    None
}

/// Whether this host says it runs arm64 code, so that a skip is a failure.
fn promised() -> Option<&'static str> {
    ["LSC_ARM64_RUNS", "LSC_QEMU_AARCH64_RUNS"].into_iter().find(|v| std::env::var_os(v).is_some())
}

#[test]
fn split_byte_chunks_passes_on_arm64() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(PROGRAM)).unwrap();
    let want = expected(&source);
    assert!(!want.is_empty(), "{PROGRAM} has no `// expect:` lines");
    let program = built_arm64();
    let Some((how, output)) = run_arm64(&program) else {
        if let Some(var) = promised() {
            panic!("{PROGRAM} for arm64: nothing here runs it, and {var} says this host runs arm64 code");
        }
        eprintln!(
            "runtime_byte_scan_arm64: skipped: this host runs no arm64 build (no binfmt_misc entry, no qemu-aarch64 on PATH)"
        );
        return;
    };
    let got = text(&output.stdout);
    assert!(
        output.status.success(),
        "{PROGRAM} for arm64, run {how}: {:?}\nstdout:\n{got}\nstderr:\n{}",
        output.status,
        text(&output.stderr)
    );
    let got_lines: Vec<String> = got.lines().map(str::to_string).collect();
    assert_eq!(got_lines, want, "{PROGRAM} for arm64, run {how}: its output against its `// expect:` lines");
    eprintln!("runtime_byte_scan_arm64: ran {how}: {} lines as expected", want.len());
}

#[test]
fn the_expected_lines_are_read_in_order() {
    let lines = expected("// expect: a\nx\n// expect: b 2\n//expect: no\n");
    assert_eq!(lines, ["a", "b 2"]);
}
