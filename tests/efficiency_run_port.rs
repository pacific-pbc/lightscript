//! The LightScript port of `bench/efficiency/run.sh` (`bench/efficiency/run`)
//! prints the lines the bash script printed, on a stand-in repository,
//! `tests/efficiency_ports/run-root`: two benchmarks (one that does not
//! build), one C benchmark and a two-file steady, built by this lsc. Times,
//! the load, the core count, the binary's size and the output folder vary,
//! so the test masks them and compares the rest with `run/run.expected`,
//! which is run.sh's output on the same stand-in, masked the same way, taken
//! on an arm64 Linux host on Oct 7 2026.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

// The value between `: ` and ` s` on a timing line.
fn mask_time(line: &str) -> String {
    // Search for ` s` after the `: `: `compile steady: 0.45 s` has an
    // earlier ` s` in its name.
    let Some(from) = line.find(": ") else {
        return line.to_string();
    };
    match line[from + 2..].find(" s") {
        Some(to) => format!("{}<t>{}", &line[..from + 2], &line[from + 2 + to..]),
        None => line.to_string(),
    }
}

fn mask(stdout: &str, fake_root: &Path) -> String {
    let fake_root = fake_root.display().to_string();
    let mut lines = Vec::new();
    for line in stdout.lines() {
        // lsc ends a failed build with the `lsc doc` line (src/doc.rs), which
        // the lsc of Oct 7 did not print; the port passes it through.
        if line.starts_with("the language reference") {
            continue;
        }
        let line = line.replace(&fake_root, "<root>");
        let masked = if line.starts_with("load: ") {
            "load: <load>".to_string()
        } else if let Some(cores) = line.strip_prefix("cores: ") {
            assert!(cores.parse::<u32>().is_ok(), "{line}");
            "cores: <n>".to_string()
        } else if let Some(out) = line.strip_prefix("outputs in ") {
            assert!(Path::new(out).is_dir(), "{line}");
            "outputs in <out>".to_string()
        } else if line.starts_with("steady binary: ") {
            "steady binary: <n> bytes".to_string()
        } else if line.contains(" s (") || line.ends_with(" s") {
            mask_time(&line)
        } else {
            line
        };
        lines.push(masked);
    }
    lines.join("\n") + "\n"
}

#[test]
fn the_port_prints_what_run_sh_printed() {
    let fake_root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("efficiency-run");
    let _ = std::fs::remove_dir_all(&fake_root);
    copy_dir(&root().join("tests/efficiency_ports/run-root"), &fake_root);
    std::fs::create_dir_all(fake_root.join("target/release")).unwrap();
    std::os::unix::fs::symlink(lsc_test_compiler::path(), fake_root.join("target/release/lsc")).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .arg("run")
        .arg(root().join("bench/efficiency/run"))
        .arg("--")
        .arg("2")
        .current_dir(&fake_root)
        .env("PWD", &fake_root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{stdout}{}", String::from_utf8_lossy(&out.stderr));
    let want = std::fs::read_to_string(root().join("bench/efficiency/run/run.expected")).unwrap();
    assert_eq!(mask(&stdout, &fake_root), want);
}

/// The frozen copy of steady that `run` times (bench/efficiency/README.md,
/// item 3) still checks, from the sources `run` builds. No other test reads
/// it, so breaking changes left it failing unseen until the R-day sweep.
/// A change that breaks it runs its `lsc fix` migration on the
/// copy, which otherwise stays frozen. It names both of the copy's folders
/// in full, so CI picks it for a change in either (affected.lsc's naming
/// rule).
#[test]
fn the_frozen_steady_copy_checks() {
    let main = root().join("bench/efficiency/steady/main.lsc");
    let lib = root().join("bench/efficiency/steady/lib");
    let out = Command::new(lsc_test_compiler::path()).arg("check").arg(&main).arg(&lib).output().unwrap();
    assert!(
        out.status.success(),
        "`lsc check` of {} failed; run `lsc fix` on it:\n{}",
        main.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}
