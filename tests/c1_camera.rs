//! C1: the `camera` capability in the checker and where it builds
//! (docs/c1-camera.md). Each tests/camera/*.lsc passes `lsc check` with no
//! warnings. Every native build, macOS included, and the node target refuse
//! it, since no target has a camera backend until the camera milestone.
//! On arm64 macOS the refusal names
//! `--unstable-macos-camera`, which
//! every other target refuses. Plain camera data builds and runs on every
//! target (G1a's rule). The checker's errors are cases in
//! tests/errors/c1-*.lsc.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

const NO_BACKEND: &str =
    "the camera capability needs macOS (AVFoundation); this target has no camera backend";

/// Whether this host's native build is for arm64 macOS.
const ARM64_MACOS: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// The flag's error in a build for `built_for`, another target (item 5.3).
fn elsewhere(built_for: &str) -> String {
    format!(
        "`--unstable-macos-camera` works only in a build for arm64 macOS, and this one is for {built_for}: drop the flag"
    )
}

/// This host as the flag's error names a native build for it.
fn host_name() -> String {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { std::env::consts::ARCH };
    let os = match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        other => other,
    };
    format!("{arch} {os}")
}

/// Every refusal these builds take runs the old scans too and fails where
/// they differ from the fast ones (`LSC_REFUSAL_SCANS=verify`).
fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_REFUSAL_SCANS", "verify");
    command
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sources() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("camera");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in {}", dir.display());
    files
}

/// Plain camera data, with no `camera`, no call and no handle, is data:
/// no target refuses it (Oct 3 2026, G1a's rule). It
/// touches no camera.
/// 1. Natively, a program that makes each camera struct builds and runs.
/// 2. On node, a program that names `CameraFormat` and `CameraFrame` in its
///    signatures builds and runs. The node target makes no built-in struct
///    from a literal, `GpuBudget(...)` included, so the literals are tested
///    natively only.
#[test]
fn plain_camera_data_builds_everywhere() {
    let dir = scratch("c1-camera-data");
    let path = dir.join("data.lsc");
    std::fs::write(
        &path,
        "fn main[log]():\n  f = CameraFormat(width: 640, height: 480, fps: 30)\n  b = CameraBudget(maxWidth: 1920, maxHeight: 1080, maxFps: 60, maxOpen: 2)\n  e = CameraError(message: \"none\")\n  i = CameraInfo(id: \"x\", name: \"y\", formats: [f])\n  print(f'${f.width} ${b.maxOpen} ${e.message} ${i.formats.length()}')\n",
    )
    .unwrap();
    let run = lsc().args(["run", "--dev"]).arg(&path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout == "640 2 none 1\n",
        "{stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let path = dir.join("signatures.lsc");
    std::fs::write(
        &path,
        "fn area(f: CameraFormat) -> int:\n  f.width * f.height\n\nfn size(frame: CameraFrame) -> int:\n  frame.bytes.length()\n\nfn main[log]():\n  print(1)\n",
    )
    .unwrap();
    for args in [vec!["run", "--dev"], vec!["run", "--dev", "--target", "node"]] {
        let run = lsc().args(&args).arg(&path).output().unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && stdout == "1\n",
            "{args:?}:\n{stdout}{}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

/// `lsc caps` lists `camera` among `main`'s capabilities, and then reports
/// that the program does not build for node.
#[test]
fn caps_lists_camera() {
    let path = sources().into_iter().next().unwrap();
    let caps = lsc().args(["caps", "--target", "node"]).arg(&path).output().unwrap();
    let stdout = String::from_utf8_lossy(&caps.stdout);
    let stderr = String::from_utf8_lossy(&caps.stderr);
    assert!(stdout.lines().any(|l| l.starts_with("camera: ")), "{stdout}");
    assert!(!caps.status.success() && stderr.contains(NO_BACKEND), "{stderr}");
}

/// The flag `--unstable-macos-camera` on `build` and `run` (and
/// `ir`, until it went with the Rust lsc):
/// 1. In a build for any other target, it is an error that names the
///    target, for a program that uses no camera too: natively on any host
///    but arm64 macOS, and with `--target node` on every host. Nothing is
///    written. A second flag is an error too.
/// 2. On arm64 macOS, a program that uses no camera builds and runs with
///    it as without it.
/// 3. `lsc check` takes no such flag: it fails with lsc's usage, as before
///    the flag, and checks the program without it.
/// 4. After the first source, `lsc run` passes it to the program.
#[test]
fn the_macos_camera_flag_is_for_arm64_macos_alone() {
    let dir = scratch("c1-camera-flag");
    let path = dir.join("plain.lsc");
    std::fs::write(&path, "fn main[log]():\n  _ <= log.out(\"plain\")\n").unwrap();
    let echo = dir.join("echo.lsc");
    std::fs::write(&echo, "fn main[args, log]():\n  for a in args.list():\n    _ <= log.out(a)\n").unwrap();
    let exe = dir.join("plain");
    let node = dir.join("plain.mjs");
    let flag = "--unstable-macos-camera";
    // `lsc ir` took the flag too until it went with the Rust lsc.
    let native: [Vec<&str>; 2] = [vec!["build", "-o", exe.to_str().unwrap()], vec!["run"]];
    for args in &native {
        let out = lsc().args(args).arg(flag).arg(&path).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        if ARM64_MACOS {
            assert!(out.status.success(), "{args:?}: {stderr}");
            if args[0] == "run" {
                assert_eq!(stdout, "plain\n", "{args:?}");
            }
        } else {
            assert!(!out.status.success() && stderr.contains(&elsewhere(&host_name())), "{args:?}: {stderr}");
            assert!(stdout.is_empty(), "{args:?}: {stdout}");
        }
        let twice = lsc().args(args).args([flag, flag]).arg(&path).output().unwrap();
        let stderr = String::from_utf8_lossy(&twice.stderr);
        assert!(
            !twice.status.success() && stderr.contains("`--unstable-macos-camera` is given twice"),
            "{args:?} twice: {stderr}"
        );
    }
    if !ARM64_MACOS {
        assert!(!exe.exists(), "`lsc build {flag}` wrote {}", exe.display());
    }
    for args in
        [vec!["build", "--target", "node", "-o", node.to_str().unwrap()], vec!["run", "--target", "node"]]
    {
        let out = lsc().args(&args).arg(flag).arg(&path).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(&elsewhere("`--target node`")),
            "{args:?}: {stderr}"
        );
    }
    assert!(!node.exists(), "`lsc build --target node {flag}` wrote {}", node.display());
    let check = lsc().args(["check", flag]).arg(&path).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success() && stderr.contains("usage:"), "`lsc check {flag}`: {stderr}");
    let check = lsc().arg("check").arg(&path).output().unwrap();
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let run = lsc().arg("run").arg(&echo).args([flag, "x"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout == format!("{flag}\nx\n"),
        "{stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
