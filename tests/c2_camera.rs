//! C2: the camera programs under tests/camera/ against the native build
//! (docs/c1-camera.md). Until the camera milestone no target has a camera backend: `lsc check`
//! passes each program, and `lsc build` and `lsc run` refuse it natively on every host, macOS
//! included: on arm64 macOS with a diagnostic that names `--unstable-macos-camera`, and on every
//! other host with the same one. Also: no image or video file
//! sits under `tests/camera/`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

const NO_BACKEND: &str =
    "the camera capability needs macOS (AVFoundation); this target has no camera backend";

/// A build for arm64 macOS without `--unstable-macos-camera`
/// (docs/c1-camera.md, "Where it builds", item 5.1).
const MACOS_CAMERA_OFF: &str = "the camera on macOS is unstable and off by default: pass `--unstable-macos-camera` to `lsc build` or `lsc run`";

/// What a native build on this host refuses a camera program with.
fn native_refusal() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) { MACOS_CAMERA_OFF } else { NO_BACKEND }
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `no_device.lsc` (`camera.list` and `camera.open` under `camera.only([])`)
/// and `surface.lsc` (every call, narrowing and handle) check, and a native
/// `lsc build` or `lsc run` refuses each, on every host (`native_refusal`).
/// The refusal comes before code generation, so nothing links or runs.
#[test]
fn a_native_build_refuses_a_camera_program_on_every_host() {
    let dir = scratch("c2-camera-refused");
    for name in ["no_device", "surface"] {
        let source = root().join(format!("tests/camera/{name}.lsc"));
        let check = lsc().args(["check", "--dev"]).arg(&source).output().unwrap();
        assert!(check.status.success(), "{name}: `lsc check`:\n{}", String::from_utf8_lossy(&check.stderr));
        let exe = dir.join(name);
        let build = lsc().args(["build", "--dev", "-o"]).arg(&exe).arg(&source).output().unwrap();
        let run = lsc().args(["run", "--dev"]).arg(&source).output().unwrap();
        for (command, out) in [("build", &build), ("run", &run)] {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let refused = !out.status.success() && stderr.contains(native_refusal());
            assert!(refused, "{name}: `lsc {command}`:\n{stderr}");
        }
        assert!(!exe.exists(), "{name}: `lsc build` wrote {}", exe.display());
    }
}

/// E5: no image, video or raw frame file under tests/camera/, and no file
/// over 1 MB there.
#[test]
fn no_media_under_tests_camera() {
    const REFUSED: [&str; 11] =
        ["mov", "mp4", "png", "jpg", "jpeg", "heic", "raw", "bgra", "yuv", "nv12", "bin"];
    fn walk(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(&path, found);
                continue;
            }
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if REFUSED.contains(&extension.as_str()) {
                found.push(format!("{}: a .{extension} file", path.display()));
            }
            if meta.len() > 1024 * 1024 {
                found.push(format!("{}: {} bytes, over 1 MB", path.display(), meta.len()));
            }
        }
    }
    let mut found = Vec::new();
    walk(&root().join("tests/camera"), &mut found);
    assert!(found.is_empty(), "media under tests/camera/:\n{}", found.join("\n"));
}
